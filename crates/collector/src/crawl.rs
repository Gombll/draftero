use crate::parse::{apply_timeline, parse_match};
use crate::riot::{Error, Riot};
use data::Db;
use model::{Catalog, ChampionId, CollectorState, CollectorStatus, Role};
use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::sync::watch;

/// Divisiones de partida; después la cola crece con los rivales encontrados.
const SEEDS: [(&str, &str); 4] = [("EMERALD", "I"), ("DIAMOND", "IV"), ("PLATINUM", "I"), ("DIAMOND", "II")];
const RECHECK: i64 = 12 * 3600;
const LOOKBACK: i64 = 21 * 86_400;

/// Lo que la app puede cambiar mientras el recolector trabaja.
#[derive(Clone, Debug, Default)]
pub struct Control {
    pub key: Option<String>,
    pub enabled: bool,
    pub in_game: bool,
    pub platforms: Vec<String>,
    pub pool: HashSet<ChampionId>,
    /// Consultar OP.GG, y qué rol completar primero.
    pub global: bool,
    pub role: Option<Role>,
    /// Solo pruebas.
    pub base: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Step {
    Stored,
    Skipped,
    Queued,
    Seeded,
    /// Nada nuevo por ahora.
    Idle,
}

fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}
fn db_err(e: impl std::fmt::Display) -> Error {
    Error::Db(e.to_string())
}

/// Un paso pequeño, para poder pausar entre peticiones.
pub(crate) async fn step(api: &Riot, db: &Mutex<Db>, catalog: &Catalog, patches: &[String; 2], control: &Control) -> Result<Step, Error> {
    let next = db.lock().unwrap().next_pending().map_err(db_err)?;
    if let Some(id) = next {
        let m = match api.get("americas", &format!("/lol/match/v5/matches/{id}")).await {
            Err(Error::NotFound) => {
                db.lock().unwrap().finish_pending(&id).map_err(db_err)?;
                return Ok(Step::Skipped);
            }
            r => r?,
        };
        let mut row = parse_match(&m, catalog).filter(|r| patches.contains(&r.patch));
        if let Some(row) = &mut row {
            // La línea de tiempo cuesta otra petición: siempre para tus
            // campeones y en una de cada cuatro partidas para el resto.
            let sampled = id.bytes().last().is_some_and(|b| b % 4 == 0);
            if sampled || row.parts.iter().any(|p| control.pool.contains(&p.champion)) {
                match api.get("americas", &format!("/lol/match/v5/matches/{id}/timeline")).await {
                    Ok(t) => apply_timeline(row, &m, &t, catalog),
                    Err(Error::Key) => return Err(Error::Key),
                    Err(_) => {} // sin ella la partida sigue sirviendo
                }
            }
        }
        let mut db = db.lock().unwrap();
        let stored = row.is_some();
        if let Some(row) = row {
            db.insert_match(&row).map_err(db_err)?;
            let platform = id.split('_').next().unwrap_or("");
            let people = m["metadata"]["participants"].as_array().into_iter().flatten().filter_map(|p| p.as_str());
            db.add_players(platform, people).map_err(db_err)?;
        }
        db.finish_pending(&id).map_err(db_err)?;
        return Ok(if stored { Step::Stored } else { Step::Skipped });
    }

    let t = now();
    let player = db.lock().unwrap().next_player(&control.platforms, t, t - RECHECK).map_err(db_err)?;
    if let Some(p) = player {
        let ids = match api.get("americas", &format!("/lol/match/v5/matches/by-puuid/{p}/ids?queue=420&count=20&startTime={}", t - LOOKBACK)).await {
            Err(Error::NotFound) => return Ok(Step::Skipped),
            r => r?,
        };
        let ids: Vec<String> = ids.as_array().into_iter().flatten().filter_map(|x| x.as_str().map(str::to_owned)).collect();
        db.lock().unwrap().add_pending(&ids).map_err(db_err)?;
        return Ok(Step::Queued);
    }

    // Sin jugadores: sembrar desde la clasificación, alternando servidor.
    if control.platforms.is_empty() {
        return Ok(Step::Idle);
    }
    let cursor: usize = db.lock().unwrap().setting("seed").map_err(db_err)?.and_then(|s| s.parse().ok()).unwrap_or(0);
    let platform = &control.platforms[cursor % control.platforms.len()];
    let turn = cursor / control.platforms.len();
    let ((tier, division), page) = (SEEDS[turn % SEEDS.len()], turn / SEEDS.len() + 1);
    let list = api.get(&platform.to_lowercase(), &format!("/lol/league/v4/entries/RANKED_SOLO_5x5/{tier}/{division}?page={page}")).await?;
    let people: Vec<&str> = list.as_array().into_iter().flatten().filter_map(|e| e["puuid"].as_str()).collect();
    let mut db = db.lock().unwrap();
    db.set_setting("seed", &(cursor + 1).to_string()).map_err(db_err)?;
    if people.is_empty() {
        return Ok(Step::Idle);
    }
    db.add_players(platform, people.into_iter()).map_err(db_err)?;
    Ok(Step::Seeded)
}

/// Bucle de fondo. Termina cuando desaparece la app (`control` cerrado).
pub async fn run(db: Arc<Mutex<Db>>, catalog: Arc<Catalog>, patches: [String; 2], mut control: watch::Receiver<Control>, status: watch::Sender<CollectorStatus>) {
    let mut api: Option<(String, Riot)> = None;
    let mut rejected: Option<String> = None;
    let publish = |state: CollectorState, detail: &str| {
        let matches = db.lock().unwrap().match_count(&patches).unwrap_or(0);
        status.send_if_modified(|s| {
            let new = CollectorStatus { state, detail: detail.into(), matches };
            let changed = *s != new;
            *s = new;
            changed
        });
    };
    loop {
        let c = control.borrow_and_update().clone();
        let blocked = match &c.key {
            None => Some((CollectorState::NoKey, "")),
            Some(k) if rejected.as_ref() == Some(k) => Some((CollectorState::KeyRejected, "Caducó o no tiene permiso. Pega una nueva en Ajustes")),
            _ if !c.enabled => Some((CollectorState::Disabled, "")),
            _ if c.in_game => Some((CollectorState::Paused, "")),
            _ => None,
        };
        if let Some((state, detail)) = blocked {
            publish(state, detail);
            if control.changed().await.is_err() {
                return;
            }
            continue;
        }
        let key = c.key.clone().unwrap_or_default();
        if api.as_ref().is_none_or(|(k, _)| *k != key) {
            match Riot::new(&key, c.base.clone()) {
                Ok(r) => api = Some((key.clone(), r)),
                Err(_) => { rejected = Some(key); continue; }
            }
        }
        let riot = &api.as_ref().unwrap().1;
        let result = tokio::select! {
            r = step(riot, &db, &catalog, &patches, &c) => r,
            // Pausar o cambiar la clave no espera al turno en curso.
            r = control.changed() => { if r.is_err() { return; } continue; }
        };
        let rest = match result {
            Ok(Step::Idle) => { publish(CollectorState::Waiting, "Al día por ahora"); 600 }
            Ok(_) => { publish(CollectorState::Running, ""); 0 }
            Err(Error::Key) => { rejected = Some(key); 0 }
            Err(e) => { publish(CollectorState::Waiting, &e.to_string()); 30 }
        };
        if rest > 0 {
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_secs(rest)) => {}
                r = control.changed() => if r.is_err() { return; },
            }
        }
    }
}

#[cfg(test)]
mod tests;
