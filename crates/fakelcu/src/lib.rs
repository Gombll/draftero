//! Imita los endpoints de la LCU que usa la app, con estado inspeccionable.
use axum::{
    extract::{ws::{Message, WebSocket, WebSocketUpgrade}, Path, State},
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
    routing::{any, get, patch, put},
    Json, Router,
};
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use tokio::sync::broadcast;

pub const AUTH: &str = "Basic cmlvdDpwcnVlYmE="; // riot:prueba

pub struct Inner {
    pub phase: String,
    pub session: Option<Value>,
    pub map_id: i64,
    pub pages: Vec<Value>,
    pub current_page: i64,
    pub max_pages: usize,
    pub item_sets: Value,
    pub eog: Value,
    pub mastery: Value,
    /// Todas las escrituras recibidas: (método, ruta).
    pub writes: Vec<(String, String)>,
}

#[derive(Clone)]
pub struct Fake {
    pub state: Arc<Mutex<Inner>>,
    events: broadcast::Sender<String>,
    pub port: u16,
}

fn denied() -> axum::response::Response {
    (StatusCode::FORBIDDEN, Json(json!({"errorCode":"FORBIDDEN"}))).into_response()
}
fn missing() -> axum::response::Response {
    (StatusCode::NOT_FOUND, Json(json!({"errorCode":"RESOURCE_NOT_FOUND"}))).into_response()
}

impl Fake {
    pub async fn start(port: u16) -> Fake {
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", port)).await.expect("puerto libre");
        let fake = Fake {
            state: Arc::new(Mutex::new(Inner {
                phase: "None".into(),
                session: None,
                map_id: 11,
                pages: vec![json!({"id": 1, "name": "Mi página", "isDeletable": true, "isEditable": true,
                    "primaryStyleId": 8000, "subStyleId": 8100, "selectedPerkIds": [8005,9111,9104,8014,8139,8135,5005,5008,5001]})],
                current_page: 1,
                max_pages: 3,
                item_sets: json!({"accountId": 7, "timestamp": 1, "campoNuevo": "x",
                    "itemSets": [{"uid": "mio", "title": "Set propio", "blocks": [], "otroCampo": 5}]}),
                eog: Value::Null,
                mastery: json!([]),
                writes: vec![],
            })),
            events: broadcast::channel(64).0,
            port: listener.local_addr().unwrap().port(),
        };
        let app = Router::new()
            .route("/", any(ws))
            .route("/lol-gameflow/v1/gameflow-phase", get(|State(f): State<Fake>| async move { Json(json!(f.state.lock().unwrap().phase)) }))
            .route("/lol-gameflow/v1/session", get(|State(f): State<Fake>| async move {
                let s = f.state.lock().unwrap();
                Json(json!({"phase": s.phase, "map": {"id": s.map_id, "gameMode": "CLASSIC"}, "gameData": {"queue": {"id": 420, "mapId": s.map_id, "gameMode": "CLASSIC"}}}))
            }))
            .route("/lol-champ-select/v1/session", get(|State(f): State<Fake>| async move {
                f.state.lock().unwrap().session.clone().map_or_else(missing, |s| Json(s).into_response())
            }))
            .route("/lol-champ-select/v1/pickable-champion-ids", get(|| async { Json(json!((1..1000).collect::<Vec<_>>())) }))
            .route("/lol-champ-select/v1/session/my-selection", patch(spells))
            .route("/lol-summoner/v1/current-summoner", get(|| async { Json(json!({"summonerId": 42, "puuid": "yo", "gameName": "Prueba"})) }))
            .route("/lol-champion-mastery/v1/local-player/champion-mastery", get(|State(f): State<Fake>| async move { Json(f.state.lock().unwrap().mastery.clone()) }))
            .route("/lol-end-of-game/v1/eog-stats-block", get(|State(f): State<Fake>| async move {
                let v = f.state.lock().unwrap().eog.clone();
                if v.is_null() { missing() } else { Json(v).into_response() }
            }))
            .route("/lol-perks/v1/inventory", get(|State(f): State<Fake>| async move {
                let s = f.state.lock().unwrap();
                Json(json!({"ownedPageCount": s.max_pages, "customPageCount": s.pages.len(), "canAddCustomPage": s.pages.len() < s.max_pages}))
            }))
            .route("/lol-perks/v1/pages", get(|State(f): State<Fake>| async move { Json(json!(f.state.lock().unwrap().pages)) }).post(add_page))
            .route("/lol-perks/v1/pages/{id}", put(put_page))
            .route("/lol-perks/v1/currentpage", put(|State(f): State<Fake>, Json(id): Json<i64>| async move {
                let mut s = f.state.lock().unwrap();
                s.writes.push(("PUT".into(), "currentpage".into()));
                s.current_page = id;
                StatusCode::CREATED
            }))
            .route("/lol-item-sets/v1/item-sets/{id}/sets", get(|State(f): State<Fake>| async move { Json(f.state.lock().unwrap().item_sets.clone()) })
                .put(|State(f): State<Fake>, Json(v): Json<Value>| async move {
                    let mut s = f.state.lock().unwrap();
                    s.writes.push(("PUT".into(), "item-sets".into()));
                    s.item_sets = v;
                    StatusCode::NO_CONTENT
                }))
            .layer(axum::middleware::from_fn(|h: HeaderMap, req: axum::extract::Request, next: axum::middleware::Next| async move {
                if h.get("authorization").and_then(|v| v.to_str().ok()) == Some(AUTH) { next.run(req).await } else { denied() }
            }))
            .with_state(fake.clone());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        fake
    }

    fn emit(&self, uri: &str, data: Value) {
        let name = format!("OnJsonApiEvent{}", uri.replacen('/', "_", 1).replace("/v1/", "_v1_"));
        let _ = self.events.send(json!([8, name, {"uri": uri, "eventType": "Update", "data": data}]).to_string());
    }

    pub fn set_phase(&self, phase: &str) {
        self.state.lock().unwrap().phase = phase.into();
        self.emit("/lol-gameflow/v1/gameflow-phase", json!(phase));
    }

    pub fn set_session(&self, session: Value) {
        self.state.lock().unwrap().session = Some(session.clone());
        self.emit("/lol-champ-select/v1/session", session);
    }
}

async fn spells(State(f): State<Fake>, Json(v): Json<Value>) -> axum::response::Response {
    let mut s = f.state.lock().unwrap();
    s.writes.push(("PATCH".into(), "my-selection".into()));
    let Some(session) = s.session.as_mut() else { return missing() };
    let me = session["localPlayerCellId"].clone();
    for p in session["myTeam"].as_array_mut().unwrap() {
        if p["cellId"] == me {
            p["spell1Id"] = v["spell1Id"].clone();
            p["spell2Id"] = v["spell2Id"].clone();
        }
    }
    StatusCode::NO_CONTENT.into_response()
}

async fn add_page(State(f): State<Fake>, Json(mut v): Json<Value>) -> axum::response::Response {
    let mut s = f.state.lock().unwrap();
    s.writes.push(("POST".into(), "pages".into()));
    if s.pages.len() >= s.max_pages {
        return (StatusCode::BAD_REQUEST, Json(json!({"message": "Max pages reached"}))).into_response();
    }
    let id = 100 + s.pages.len() as i64;
    v["id"] = json!(id);
    v["isDeletable"] = json!(true);
    v["isEditable"] = json!(true);
    s.pages.push(v.clone());
    Json(v).into_response()
}

async fn put_page(State(f): State<Fake>, Path(id): Path<i64>, Json(v): Json<Value>) -> axum::response::Response {
    let mut s = f.state.lock().unwrap();
    s.writes.push(("PUT".into(), format!("pages/{id}")));
    match s.pages.iter_mut().find(|p| p["id"] == id) {
        Some(p) => { *p = v.clone(); Json(v).into_response() }
        None => missing(),
    }
}

async fn ws(State(f): State<Fake>, up: WebSocketUpgrade) -> impl IntoResponse {
    up.on_upgrade(move |mut sock: WebSocket| async move {
        let mut rx = f.events.subscribe();
        let mut topics: Vec<String> = vec![];
        loop {
            tokio::select! {
                m = sock.recv() => match m {
                    Some(Ok(Message::Text(t))) => {
                        if let Ok(v) = serde_json::from_str::<Value>(&t) {
                            if v[0] == 5 { topics.push(v[1].as_str().unwrap_or("").into()); }
                        }
                    }
                    Some(Ok(_)) => {}
                    _ => break,
                },
                e = rx.recv() => {
                    let Ok(e) = e else { continue };
                    let v: Value = serde_json::from_str(&e).unwrap();
                    if topics.iter().any(|t| v[1] == t.as_str())
                        && (sock.send(Message::Text("".into())).await.is_err() || sock.send(Message::Text(e.into())).await.is_err()) {
                        break;
                    }
                }
            }
        }
    })
}

/// Sesión de selección de ejemplo. `step`: 0 planificación, 1 bans, 2 picks, 3 fijado.
pub fn session(step: u8) -> Value {
    let ally = |cell: i64, champ: i64, intent: i64, pos: &str| json!({"cellId": cell, "championId": champ, "championPickIntent": intent,
        "assignedPosition": pos, "spell1Id": 4, "spell2Id": 14, "puuid": "secreto", "gameName": "Oculto", "nameVisibilityType": "HIDDEN", "team": 1});
    let foe = |cell: i64, champ: i64| json!({"cellId": cell, "championId": champ, "championPickIntent": 0, "assignedPosition": "", "puuid": "", "team": 2});
    let mine = if step == 3 { 103 } else { 0 };
    let act = |cell: i64, champ: i64, kind: &str, done: bool, now: bool| json!({"id": cell, "actorCellId": cell, "championId": champ, "type": kind,
        "completed": done, "isInProgress": now, "isAllyAction": cell < 5});
    let actions = match step {
        0 => json!([]),
        1 => json!([[act(0, 0, "ban", false, true), act(2, 0, "ban", false, true)]]),
        2 => json!([[act(2, 238, "ban", true, false)], [act(0, 54, "pick", true, false)], [act(5, 157, "pick", true, false), act(6, 86, "pick", true, false)], [act(2, 0, "pick", false, true)]]),
        _ => json!([[act(2, 238, "ban", true, false)], [act(0, 54, "pick", true, false)], [act(5, 157, "pick", true, false), act(6, 86, "pick", true, false)], [act(2, 103, "pick", true, false)]]),
    };
    let seen = step >= 2;
    json!({
        "localPlayerCellId": 2, "queueId": 420, "isCustomGame": false, "benchEnabled": false, "actions": actions,
        "timer": {"phase": (["PLANNING", "BAN_PICK", "BAN_PICK", "FINALIZATION"][step.min(3) as usize]), "adjustedTimeLeftInPhase": 27000},
        "bans": {"myTeamBans": if seen { json!([238]) } else { json!([]) }, "theirTeamBans": if seen { json!([55, -1]) } else { json!([]) }},
        "myTeam": [ally(0, if seen { 54 } else { 0 }, 54, "top"), ally(1, 0, 64, "jungle"), ally(2, mine, 0, "middle"),
                   ally(3, if seen { 222 } else { 0 }, 0, "bottom"), ally(4, 0, 0, "utility")],
        "theirTeam": [foe(5, if seen { 157 } else { 0 }), foe(6, if seen { 86 } else { 0 }), foe(7, 0), foe(8, 0), foe(9, 0)]
    })
}
