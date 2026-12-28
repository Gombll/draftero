use super::*;
use axum::{extract::State, http::StatusCode, response::IntoResponse, Json, Router};
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};

/// Respuesta real de Ahri, recortada.
const AHRI: &str = r#"class LolGetChampionAnalysis: data
class Data: strong_counters,weak_counters,synergies,core_items,boots,starter_items,fourth_items,fifth_items,summoner_spells,runes,skills
class StrongCounter: champion_id,play,win,my_win_rate
class Synergies: top,jungle
class Jungle: synergy_champion_id,play,win
class CoreItems: ids,play,win
class Runes: primary_page_id,primary_rune_ids,secondary_page_id,secondary_rune_ids,stat_mod_ids,play,win
class Skills: order,play,win

LolGetChampionAnalysis(Data([StrongCounter(14,978,557,0.57),StrongCounter(9999,10,5,0.5)],[StrongCounter(800,5047,2426,0.48)],Synergies([],[Jungle(254,7664,4037)]),CoreItems([3118,4645,3157],7378,3851),CoreItems([3020],65114,33738),CoreItems([1056,2003,2003],2051,1012),[CoreItems([3089],18020,10428),CoreItems([3157],13618,8130)],[CoreItems([3089],3095,1947),CoreItems([3135],2264,1266)],CoreItems([4,14],2038,1057),Runes(8100,[8112,8139,8140,8106],8200,[8210,8226],[5005,5008,5001],64371,32652),Skills(["W","Q","E","R"],1516,877)))"#;

fn catalog() -> Catalog {
    let champ = |id, key: &str, name: &str| (id, Champion { id, key: key.into(), name: name.into(), ..Default::default() });
    let item = |id, kind| (id, Item { id, kind, ..Default::default() });
    let tree = |id, runes: &[u32]| RuneTree { id, slots: vec![runes.iter().map(|r| Rune { id: *r, ..Default::default() }).collect()], ..Default::default() };
    let mut c = Catalog {
        version: "16.24.1".into(),
        champions: [champ(103, "Ahri", "Ahri"), champ(14, "Sion", "Sion"), champ(800, "Mel", "Mel"), champ(254, "Vi", "Vi"), champ(62, "MonkeyKing", "Wukong"),
            champ(20, "Nunu", "Nunu y Willump"), champ(161, "Velkoz", "Vel'Koz"), champ(112, "Viktor", "Viktor")].into(),
        items: [3118, 4645, 3157, 3089, 3135].map(|i| item(i, ItemKind::Completed)).into(),
        trees: vec![tree(8100, &[8112, 8139, 8140, 8106]), tree(8200, &[8210, 8226])],
        ..Default::default()
    };
    c.items.extend([item(3020, ItemKind::Boots), item(1056, ItemKind::Starter), item(2003, ItemKind::Starter)]);
    // Relleno para que la lista supere el mínimo creíble.
    c.champions.extend((1000..1060).map(|i| champ(i, &format!("Falso{i}"), "")));
    c
}

fn lanes() -> String {
    let fill: Vec<_> = (1000..1060).map(|i| format!("Mid(\"Falso{i}\",1000,500)")).collect();
    format!("class R: data\nclass Data: positions\nclass P: mid,support\nclass Mid: champion,play,win\n\nR(Data(P([Mid(\"Ahri\",370067,190000),{}],[Mid(\"Vel'Koz\",900,450),Mid(\"Nadie\",1,1)])))", fill.join(","))
}

#[test]
fn reads_the_compact_format() {
    let v = text::parse("class A: x,y\nclass B: z\n\nA([B(-1.5),B(None)],\"di \\\"hola\\\", (ya)\")").unwrap();
    assert_eq!(v, json!({"x": [{"z": -1.5}, {"z": null}], "y": "di \"hola\", (ya)"}));
    for bad in ["", "A(1)", "class A: x\n\nA(1,2)", "class A: x\n\nA(1", "class A: x\n\nA(1) sobra", "class A: x", "[1 2]", &"[".repeat(5000)] {
        assert!(text::parse(bad).is_none(), "{bad:.20}");
    }
}

#[test]
fn names_match_both_ways() {
    let c = catalog();
    for (name, id) in [("Wukong", 62), ("Nunu & Willump", 20), ("Vel'Koz", 161), ("Vi", 254), ("Viktor", 112)] {
        assert_eq!(champion_id(&c, name), Some(id), "{name}");
    }
    assert_eq!(champion_id(&c, "Vixen"), None);
    for (key, api) in [("MissFortune", "MISS_FORTUNE"), ("JarvanIV", "JARVAN_IV"), ("KSante", "KSANTE"), ("DrMundo", "DR_MUNDO"), ("Ahri", "AHRI")] {
        assert_eq!(api_name(key), api);
    }
}

async fn serve(status: StatusCode) -> (String, Arc<AtomicUsize>) {
    let calls = Arc::new(AtomicUsize::new(0));
    let app = Router::new().fallback(axum::routing::post(move |State(n): State<Arc<AtomicUsize>>, Json(q): Json<Value>| async move {
        n.fetch_add(1, SeqCst);
        if status != StatusCode::OK {
            return status.into_response();
        }
        let a = &q["params"]["arguments"];
        let reply = |t: &str| json!({"jsonrpc": "2.0", "id": 1, "result": {"content": [{"type": "text", "text": t}]}});
        Json(match (q["params"]["name"].as_str().unwrap(), a["champion"].as_str()) {
            ("lol_list_lane_meta_champions", _) => reply(&lanes()),
            (_, Some("AHRI")) => reply(AHRI),
            _ => json!({"jsonrpc": "2.0", "id": 1, "error": {"code": -32603, "message": "Unknown champion provided."}}),
        }).into_response()
    })).with_state(calls.clone());
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    (url, calls)
}

#[tokio::test]
async fn detail_becomes_matchups_and_a_build() {
    let (url, _) = serve(StatusCode::OK).await;
    let api = Opgg::new(Some(url)).unwrap();
    let mut g = Global { champion: 103, role: Some(Role::Middle), ..Default::default() };
    api.detail(&catalog(), &mut g).await.unwrap();
    assert_eq!(g.versus, vec![(800, 5047, 2426), (14, 978, 557)], "sin campeones desconocidos");
    assert_eq!(g.with, vec![(254, Role::Jungle, 7664, 4037)]);
    let b = g.build.unwrap();
    assert_eq!((b.core, b.boots, b.starter, b.situational), (vec![3118, 4645, 3157], Some(3020), vec![1056, 2003, 2003], vec![3089, 3135]));
    assert_eq!((b.runes.perks.len(), b.spells, b.skills, b.games), (9, [4, 14], vec![2, 1, 3, 4], 64371));
}

#[test]
fn jobs_follow_priority_and_freshness() {
    let mut db = Db::memory().unwrap();
    let c = Control { pool: [14].into(), role: Some(Role::Middle), ..Default::default() };
    let mut q = VecDeque::new();
    let next = |db: &Db, q: &mut VecDeque<Seat>| next_job(db, "16.24", &c, q, 1_000_000).unwrap();
    assert_eq!(next(&db, &mut q), Some(Job::List));
    let g = |champion, role, games| Global { champion, role: Some(role), games, ..Default::default() };
    db.save_global_list(&[g(103, Role::Middle, 10), g(254, Role::Jungle, 99), g(14, Role::Top, 5)]).unwrap();
    db.set_setting("global_list", "16.24|999000").unwrap();
    q.push_back((800, Role::Utility));
    assert_eq!(next(&db, &mut q), Some(Job::Detail((800, Role::Utility), true)));
    let done = |g: Global| Global { at: 999_000, patch: "16.24".into(), ..g };
    db.save_global(&done(g(800, Role::Utility, 0))).unwrap();
    for want in [(14, Role::Top), (103, Role::Middle), (254, Role::Jungle)] {
        assert_eq!(next(&db, &mut q), Some(Job::Detail(want, false)));
        db.save_global(&done(g(want.0, want.1, 1))).unwrap();
    }
    assert_eq!(next(&db, &mut q), None);
    assert!(q.is_empty());
    db.set_setting("global_list", "16.23|999000").unwrap();
    assert_eq!(next(&db, &mut q), Some(Job::List), "un parche nuevo renueva todo");
}

fn control(url: String) -> Control {
    Control { global: true, in_game: true, role: Some(Role::Middle), base: Some(url), ..Default::default() }
}

#[tokio::test]
async fn loop_pauses_in_game_and_serves_what_is_on_screen() {
    let (url, calls) = serve(StatusCode::OK).await;
    let db = Arc::new(Mutex::new(Db::memory().unwrap()));
    let (ctx, crx) = watch::channel(control(url));
    let (wtx, wrx) = mpsc::unbounded_channel();
    let (ntx, mut nrx) = watch::channel(News::default());
    tokio::spawn(run(db.clone(), Arc::new(catalog()), crx, wrx, ntx));
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(calls.load(SeqCst), 0, "en partida no hay tráfico");
    wtx.send((103, Role::Middle)).unwrap();
    ctx.send_modify(|c| c.in_game = false);
    tokio::time::timeout(Duration::from_secs(8), nrx.wait_for(|n| n.revision >= 2)).await.unwrap().unwrap();
    let g = db.lock().unwrap().global(103, Role::Middle).unwrap().unwrap();
    assert!(g.build.is_some() && g.games == 370_067);
    // La cola de fondo mantiene su ritmo aunque la pantalla repita el aviso.
    let before = calls.load(SeqCst);
    for _ in 0..10 {
        wtx.send((103, Role::Middle)).unwrap();
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    assert!(calls.load(SeqCst) - before <= 1);
}

#[tokio::test]
async fn backs_off_when_refused() {
    let (url, calls) = serve(StatusCode::TOO_MANY_REQUESTS).await;
    let (_ctx, crx) = watch::channel(Control { in_game: false, ..control(url) });
    let (wtx, wrx) = mpsc::unbounded_channel();
    let (ntx, mut nrx) = watch::channel(News::default());
    tokio::spawn(run(Arc::new(Mutex::new(Db::memory().unwrap())), Arc::new(catalog()), crx, wrx, ntx));
    tokio::time::timeout(Duration::from_secs(5), nrx.wait_for(|n| n.error.is_some())).await.unwrap().unwrap();
    for _ in 0..5 { wtx.send((103, Role::Middle)).unwrap(); }
    tokio::time::sleep(Duration::from_millis(900)).await;
    assert_eq!(calls.load(SeqCst), 1, "no insiste aunque se le pida");
}

/// Contra el servicio real, con pocas consultas: `cargo test -p collector -- --ignored`
#[tokio::test]
#[ignore]
async fn real_service() {
    let dir = std::env::temp_dir().join(format!("draftero-opgg-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let c = crate::load_catalog(&dir).await.unwrap();
    std::fs::remove_dir_all(dir).unwrap();
    let api = Opgg::new(None).unwrap();
    let l = api.lanes(&c).await.unwrap();
    let seen: std::collections::HashSet<_> = l.iter().map(|g| g.champion).collect();
    println!("{} combinaciones, {} campeones distintos de {}", l.len(), seen.len(), c.champions.len());
    println!("sin rol: {:?}", c.champions.values().filter(|x| !seen.contains(&x.id)).map(|x| &x.name).collect::<Vec<_>>());
    assert!(l.len() > 200 && seen.len() >= c.champions.len() - 5);
    // Los de nombre más raro.
    for key in ["Ahri", "MonkeyKing", "Nunu", "Renata", "Velkoz", "Belveth", "JarvanIV", "DrMundo", "KSante", "Leblanc", "Fiddlesticks", "AurelionSol", "RekSai", "MasterYi"] {
        let id = c.champions.values().find(|x| x.key == key).unwrap().id;
        let mut g = l.iter().filter(|g| g.champion == id).max_by_key(|g| g.games).unwrap().clone();
        api.detail(&c, &mut g).await.unwrap_or_else(|e| panic!("{key}: {e}"));
        let b = g.build.as_ref().unwrap_or_else(|| panic!("{key} sin build"));
        println!("{key:13} {:?} {} partidas, {} rivales, {} dúos, núcleo {:?}, {} niveles", g.role.unwrap(), g.games, g.versus.len(), g.with.len(), b.core, b.skills.len());
        assert!(!g.versus.is_empty() && !g.with.is_empty() && b.core.len() == 3, "{key}");
        tokio::time::sleep(Duration::from_millis(700)).await;
    }
}
