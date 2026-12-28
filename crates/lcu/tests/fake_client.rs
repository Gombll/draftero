use fakelcu::Fake;
use lcu::{Endpoint, Lcu, Update};
use model::*;
use serde_json::json;
use std::sync::{Arc, RwLock};
use std::time::Duration;

fn build() -> Build {
    Build {
        champion: 103, title: "Estándar".into(), spells: [4, 14], starter: vec![1056, 2003, 2003], boots: Some(3020),
        core: vec![6655, 4645], runes: Runes { primary_style: 8100, sub_style: 8200, perks: vec![8112, 8139, 8138, 8135, 8226, 8237, 5008, 5008, 5001] },
        ..Default::default()
    }
}
async fn setup() -> (Fake, Lcu) {
    let f = Fake::start(0).await;
    let c = Lcu::new(&Endpoint::new(f.port, "prueba", false)).unwrap();
    (f, c)
}
const ALL: [ExportPart; 3] = [ExportPart::Runes, ExportPart::Items, ExportPart::Spells];

#[tokio::test]
async fn exports_everything_and_keeps_user_data() {
    let (f, c) = setup().await;
    f.set_session(fakelcu::session(3));
    for _ in 0..2 { // la segunda vez reutiliza, no duplica
        let r = c.export(&build(), "Ahri", &ALL, true).await;
        assert!(r.iter().all(|x| x.ok), "{r:?}");
    }
    let s = f.state.lock().unwrap();
    assert_eq!(s.pages.len(), 2);
    assert_eq!(s.pages[0]["name"], "Mi página");
    assert_eq!(s.current_page, 101);
    let sets = s.item_sets["itemSets"].as_array().unwrap();
    assert_eq!(sets.len(), 2);
    assert_eq!((&sets[0]["otroCampo"], &s.item_sets["campoNuevo"]), (&json!(5), &json!("x")));
    assert_eq!(sets[1]["blocks"][0]["items"][1], json!({"id": "2003", "count": 2}));
    let me = &s.session.as_ref().unwrap()["myTeam"][2];
    assert_eq!((&me["spell1Id"], &me["spell2Id"]), (&json!(4), &json!(14)), "conserva Destello en D");
}

#[tokio::test]
async fn full_rune_slots_never_delete_a_user_page() {
    let (f, c) = setup().await;
    f.state.lock().unwrap().max_pages = 1;
    let r = c.export(&build(), "Ahri", &[ExportPart::Runes], true).await;
    assert!(!r[0].ok && r[0].message.contains("páginas de runas libres"));
    assert!(f.state.lock().unwrap().writes.is_empty());
}

#[tokio::test]
async fn unreadable_or_full_item_sets_are_left_alone() {
    let (f, c) = setup().await;
    for bad in [json!([]), json!({"itemSets": "roto"}), json!({"itemSets": (0..20).map(|i| json!({"uid": i.to_string()})).collect::<Vec<_>>()})] {
        f.state.lock().unwrap().item_sets = bad;
        assert!(!c.export(&build(), "Ahri", &[ExportPart::Items], true).await[0].ok);
    }
    assert!(f.state.lock().unwrap().writes.is_empty());
}

#[tokio::test]
async fn one_failure_does_not_block_the_rest() {
    let (_f, c) = setup().await; // sin sesión: los hechizos fallan
    let r = c.export(&build(), "Ahri", &ALL, true).await;
    assert_eq!(r.iter().map(|x| x.ok).collect::<Vec<_>>(), vec![true, true, false]);
}

/// Un solo test usa la variable de entorno, así que no hay carreras.
#[tokio::test]
async fn follows_a_whole_draft_over_websocket() {
    let (f, _) = setup().await;
    std::env::set_var("DRAFTERO_FAKE_PORT", f.port.to_string());
    let (tx, mut rx) = tokio::sync::mpsc::channel(32);
    tokio::spawn(lcu::watch(Arc::new(RwLock::new(None)), tx));
    async fn next(rx: &mut tokio::sync::mpsc::Receiver<Update>) -> Update {
        tokio::time::timeout(Duration::from_secs(8), rx.recv()).await.expect("sin eventos").unwrap()
    }
    assert!(matches!(next(&mut rx).await, Update::Connected(_)));
    assert!(matches!(next(&mut rx).await, Update::Idle));
    for (step, phase) in [(0, Phase::Planning), (1, Phase::Ban), (2, Phase::Pick), (3, Phase::Finalization)] {
        f.set_session(fakelcu::session(step));
        let Update::Draft(d) = next(&mut rx).await else { panic!("esperaba draft") };
        assert_eq!(d.phase, phase);
        assert!(d.supported);
    }
    f.set_phase("InProgress");
    assert!(matches!(next(&mut rx).await, Update::InGame));
    f.state.lock().unwrap().eog = json!({"gameId": 1, "gameMode": "CLASSIC", "localPlayer": {"championId": 103}, "teams": [{"isPlayerTeam": true, "isWinningTeam": true}]});
    f.set_phase("EndOfGame");
    assert!(matches!(next(&mut rx).await, Update::Finished(g) if g.win));
    assert!(f.state.lock().unwrap().writes.is_empty(), "seguir la selección no escribe nada");
}

/// Certificado autofirmado con otro nombre, como el del cliente real.
/// Requiere `openssl s_server`; ver scripts/tls-check.sh.
#[tokio::test]
#[ignore]
async fn accepts_self_signed_tls() {
    let port = std::env::var("TLS_PORT").unwrap().parse().unwrap();
    let c = Lcu::new(&Endpoint::new(port, "prueba", true)).unwrap();
    assert_eq!(c.get("/ok.json").await.unwrap(), json!({"ok": true}));
}
