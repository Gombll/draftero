use crate::{find_endpoint, parse_draft, Endpoint, Lcu};
use futures_util::{SinkExt, StreamExt};
use model::{Draft, Role};
use serde_json::{json, Value};
use std::{path::PathBuf, sync::{Arc, RwLock}, time::Duration};
use tokio::sync::mpsc::Sender;
use tokio_tungstenite::{tungstenite::{client::IntoClientRequest, Message}, Connector};

const FLOW: &str = "OnJsonApiEvent_lol-gameflow_v1_gameflow-phase";
const SELECT: &str = "OnJsonApiEvent_lol-champ-select_v1_session";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LastGame {
    pub game_id: u64,
    pub champion: u32,
    pub role: Option<Role>,
    pub win: bool,
}

pub enum Update {
    Connected(Lcu),
    Disconnected,
    Draft(Draft),
    /// Se salió de la selección sin partida, o se volvió al menú.
    Idle,
    InGame,
    Finished(LastGame),
}

/// Sigue al cliente para siempre, reconectando cuando se cierra.
/// Termina si nadie escucha.
pub async fn watch(custom: Arc<RwLock<Option<PathBuf>>>, tx: Sender<Update>) {
    let mut was_connected = false;
    while !tx.is_closed() {
        let dir = custom.read().unwrap().clone();
        let found = tokio::task::spawn_blocking(move || find_endpoint(dir.as_deref())).await.ok().flatten();
        if let Some(endpoint) = found {
            let _ = follow(&endpoint, &tx, &mut was_connected).await;
        }
        if std::mem::take(&mut was_connected) && tx.send(Update::Disconnected).await.is_err() {
            return;
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
}

type AnyError = Box<dyn std::error::Error + Send + Sync>;

async fn follow(endpoint: &Endpoint, tx: &Sender<Update>, connected: &mut bool) -> Result<(), AnyError> {
    let lcu = Lcu::new(endpoint)?;
    let mut req = endpoint.ws_url().into_client_request()?;
    req.headers_mut().insert("Authorization", endpoint.auth.parse()?);
    let tls = native_tls::TlsConnector::builder().danger_accept_invalid_certs(true).danger_accept_invalid_hostnames(true).build()?;
    let (mut ws, _) = tokio_tungstenite::connect_async_tls_with_config(req, None, false, Some(Connector::NativeTls(tls))).await?;
    for topic in [FLOW, SELECT] {
        ws.send(Message::text(json!([5, topic]).to_string())).await?;
    }
    tx.send(Update::Connected(lcu.clone())).await?;
    *connected = true;

    // Suscribirse no entrega el estado actual: se pide una vez.
    let mut state = State { lcu, map: (0, String::new()), in_select: false };
    let phase = state.lcu.get("/lol-gameflow/v1/gameflow-phase").await?;
    state.on_phase(phase.as_str().unwrap_or("None"), tx).await?;

    while let Some(msg) = ws.next().await {
        let Message::Text(text) = msg? else { continue };
        let Ok(event) = serde_json::from_str::<Value>(&text) else { continue };
        let (data, deleted) = (&event[2]["data"], event[2]["eventType"] == "Delete");
        match event[1].as_str() {
            Some(FLOW) => state.on_phase(data.as_str().unwrap_or("None"), tx).await?,
            Some(SELECT) if !deleted && data.is_object() => state.on_session(data, tx).await?,
            _ => {}
        }
    }
    Ok(())
}

struct State {
    lcu: Lcu,
    map: (i64, String),
    in_select: bool,
}

impl State {
    async fn on_phase(&mut self, phase: &str, tx: &Sender<Update>) -> Result<(), AnyError> {
        let selecting = phase == "ChampSelect";
        if selecting && !self.in_select {
            self.in_select = true;
            self.load_map().await;
            if let Ok(s) = self.lcu.get("/lol-champ-select/v1/session").await {
                self.on_session(&s, tx).await?;
            }
            return Ok(());
        }
        self.in_select = selecting;
        match phase {
            "ChampSelect" => {}
            "GameStart" | "InProgress" | "Reconnect" => tx.send(Update::InGame).await?,
            "EndOfGame" => {
                if let Ok(v) = self.lcu.get("/lol-end-of-game/v1/eog-stats-block").await {
                    if let Some(g) = parse_last_game(&v) {
                        tx.send(Update::Finished(g)).await?;
                    }
                }
                tx.send(Update::Idle).await?;
            }
            _ => tx.send(Update::Idle).await?,
        }
        Ok(())
    }

    async fn load_map(&mut self) {
        if let Ok(v) = self.lcu.get("/lol-gameflow/v1/session").await {
            let queue = &v["gameData"]["queue"];
            let id = v["map"]["id"].as_i64().or(queue["mapId"].as_i64()).unwrap_or(0);
            let mode = queue["gameMode"].as_str().or(v["map"]["gameMode"].as_str()).unwrap_or("");
            self.map = (id, mode.to_owned());
        }
    }

    async fn on_session(&mut self, session: &Value, tx: &Sender<Update>) -> Result<(), AnyError> {
        // La sesión puede llegar antes que el cambio de fase.
        if self.map.0 == 0 {
            self.load_map().await;
        }
        tx.send(Update::Draft(parse_draft(session, self.map.0, &self.map.1))).await?;
        Ok(())
    }
}

fn parse_last_game(v: &Value) -> Option<LastGame> {
    if v["gameEndedInEarlySurrender"] == true || v["gameMode"].as_str() != Some("CLASSIC") {
        return None;
    }
    let me = &v["localPlayer"];
    let role = ["detectedTeamPosition", "selectedPosition"].iter().find_map(|k| Role::parse(me[*k].as_str()?));
    Some(LastGame {
        game_id: v["gameId"].as_u64()?,
        champion: me["championId"].as_u64().filter(|c| *c > 0)? as u32,
        role,
        win: v["teams"].as_array()?.iter().find(|t| t["isPlayerTeam"] == true)?["isWinningTeam"].as_bool()?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn last_game() {
        let v = json!({"gameId": 9, "gameMode": "CLASSIC", "localPlayer": {"championId": 103, "detectedTeamPosition": "MIDDLE"},
            "teams": [{"isPlayerTeam": false, "isWinningTeam": true}, {"isPlayerTeam": true, "isWinningTeam": false}]});
        assert_eq!(parse_last_game(&v), Some(LastGame { game_id: 9, champion: 103, role: Some(Role::Middle), win: false }));
        assert_eq!(parse_last_game(&json!({})), None);
    }
}
