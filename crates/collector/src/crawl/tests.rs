use super::*;
use axum::{extract::{Path, Request, State}, http::StatusCode, response::IntoResponse, Json, Router};
use model::*;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};

fn catalog() -> Catalog {
    let item = |id, kind| (id, Item { id, kind, ..Default::default() });
    Catalog {
        version: "16.24.1".into(),
        items: [item(3031, ItemKind::Completed), item(3094, ItemKind::Completed), item(3006, ItemKind::Boots), item(1055, ItemKind::Starter), item(2003, ItemKind::Starter), item(1038, ItemKind::Other)].into(),
        ..Default::default()
    }
}

fn game(id: &str, version: &str, secs: i64) -> Value {
    let people: Vec<Value> = (0..10).map(|i| json!({
        "participantId": i + 1, "teamId": if i < 5 { 100 } else { 200 }, "championId": i + 1, "teamPosition": Role::ALL[i % 5].code(),
        "win": i < 5, "summoner1Id": 4, "summoner2Id": 14, "item0": 3031, "item1": 3006, "item2": 1038, "gameEndedInEarlySurrender": false,
        "perks": {"statPerks": {"offense": 5005, "flex": 5008, "defense": 5001}, "styles": [
            {"style": 8000, "selections": [{"perk": 1}, {"perk": 2}, {"perk": 3}, {"perk": 4}]}, {"style": 8100, "selections": [{"perk": 5}, {"perk": 6}]}]}
    })).collect();
    json!({"metadata": {"matchId": id, "participants": (0..10).map(|i| format!("p{i}")).collect::<Vec<_>>()},
        "info": {"queueId": 420, "mapId": 11, "gameDuration": secs, "gameVersion": version, "gameCreation": 1_700_000_000_000i64, "participants": people}})
}

fn timeline() -> Value {
    let buy = |t: i64, id: i64| json!({"type": "ITEM_PURCHASED", "timestamp": t, "participantId": 1, "itemId": id});
    let up = |s: i64, kind: &str| json!({"type": "SKILL_LEVEL_UP", "timestamp": 1, "participantId": 1, "skillSlot": s, "levelUpType": kind});
    json!({"info": {"frames": [{"events": [
        buy(5000, 2003), buy(5100, 1055), buy(5200, 2003), {"type": "ITEM_UNDO", "timestamp": 5300, "participantId": 1, "beforeId": 2003, "afterId": 0},
        up(1, "NORMAL"), up(1, "EVOLVE"), up(3, "NORMAL"), {"type": "LEVEL_UP"}]}, {"events": [buy(600_000, 3094), buy(900_000, 3031)]}]}})
}

#[derive(Clone)]
struct Api { calls: Arc<AtomicUsize>, bad_key: bool }

async fn serve(bad_key: bool) -> (String, Arc<AtomicUsize>) {
    let calls = Arc::new(AtomicUsize::new(0));
    let app = Router::new().route("/{*path}", axum::routing::get(|State(a): State<Api>, Path(path): Path<String>, req: Request| async move {
        let n = a.calls.fetch_add(1, SeqCst);
        if a.bad_key || req.headers().get("x-riot-token").is_none_or(|k| k != "clave") {
            return StatusCode::FORBIDDEN.into_response();
        }
        if n == 1 { // un 429 en medio no debe perder nada
            return (StatusCode::TOO_MANY_REQUESTS, [("retry-after", "0")]).into_response();
        }
        let body = if path.contains("/entries/") { json!([{"puuid": "semilla"}]) }
            else if path.ends_with("/timeline") { timeline() }
            else if path.contains("by-puuid/semilla") { json!(["LA2_10", "LA2_11", "LA2_12", "LA2_13"]) }
            else if path.contains("by-puuid") { json!([]) }
            else {
                match path.rsplit('/').next().unwrap() {
                    "LA2_11" => game("LA2_11", "16.24.700.1", 100),
                    "LA2_12" => game("LA2_12", "16.10.1.1", 1800),
                    "LA2_13" => return StatusCode::NOT_FOUND.into_response(),
                    id => game(id, "16.24.700.1", 1800),
                }
            };
        Json(body).into_response()
    })).with_state(Api { calls: calls.clone(), bad_key });
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    (url, calls)
}

fn control(base: String) -> Control {
    Control { key: Some("clave".into()), enabled: true, platforms: vec!["LA2".into()], pool: [1].into(), base: Some(base), ..Default::default() }
}
fn patches() -> [String; 2] {
    ["16.24".into(), "16.23".into()]
}

#[tokio::test]
async fn collects_only_valid_matches() {
    let (url, _) = serve(false).await;
    let db = Mutex::new(Db::memory().unwrap());
    let c = control(url.clone());
    let api = Riot::new("clave", Some(url)).unwrap();
    let mut steps = vec![];
    for _ in 0..6 {
        steps.push(step(&api, &db, &catalog(), &patches(), &c).await.unwrap());
    }
    // siembra, cola, 13 (404), 12 (parche viejo), 11 (corta), 10 (válida)
    assert_eq!(steps, vec![Step::Seeded, Step::Queued, Step::Skipped, Step::Skipped, Step::Skipped, Step::Stored]);
    let db = db.lock().unwrap();
    assert_eq!(db.match_count(&patches()).unwrap(), 1);
    let s = &db.samples(1, Role::Top, &patches()).unwrap()[0];
    assert!(s.win && s.ordered && s.runes.is_complete());
    assert_eq!(s.items, vec![3094, 3031], "orden de compra, sin componentes");
    assert_eq!(s.starter, vec![1055, 2003], "descuenta lo deshecho");
    assert_eq!((s.skills.clone(), s.boots), (vec![1, 3], Some(3006)));
}

#[tokio::test]
async fn loop_reports_bad_key_and_pauses_in_game() {
    let (url, calls) = serve(true).await;
    let db = Arc::new(Mutex::new(Db::memory().unwrap()));
    let (ctx, crx) = watch::channel(Control { in_game: true, ..control(url) });
    let (stx, mut srx) = watch::channel(CollectorStatus::default());
    tokio::spawn(run(db, Arc::new(catalog()), patches(), crx, stx));
    let wait = Duration::from_secs(5);
    tokio::time::timeout(wait, srx.wait_for(|s| s.state == CollectorState::Paused)).await.unwrap().unwrap();
    assert_eq!(calls.load(SeqCst), 0, "en partida no hay tráfico");
    ctx.send_modify(|c| c.in_game = false);
    tokio::time::timeout(wait, srx.wait_for(|s| s.state == CollectorState::KeyRejected)).await.unwrap().unwrap();
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(calls.load(SeqCst), 1, "no insiste con una clave rechazada");
}
