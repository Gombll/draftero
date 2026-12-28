//! Estadísticas del servidor público de OP.GG (github.com/opgginc/opgg-mcp).
//! Solo se envía el campeón y el rol, nunca datos de la cuenta, y con pausas:
//! una lista al día y el detalle de cada campeón cada tres días.
mod text;

use crate::crawl::Control;
use data::Db;
use engine::Seat;
use model::*;
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::sync::{mpsc, watch};

const URL: &str = "https://mcp-api.op.gg/mcp";
const LIST_AGE: i64 = 86_400;
const DETAIL_AGE: i64 = 3 * 86_400;
/// Entre consultas de fondo y entre las que esperas en pantalla.
const PACE: Duration = Duration::from_secs(4);
const URGENT_PACE: Duration = Duration::from_millis(500);
/// Cada cuántos detalles de fondo se recalculan las sugerencias.
const BATCH: u32 = 15;

#[derive(Debug, thiserror::Error)]
pub(crate) enum Error {
    #[error("sin conexión con OP.GG")]
    Http(#[from] reqwest::Error),
    #[error("OP.GG respondió {0}")]
    Status(u16),
    #[error("OP.GG no tiene este dato")]
    Refused,
    #[error("OP.GG cambió su formato")]
    Format,
    #[error("error en la base local: {0}")]
    Db(#[from] data::Error),
}

/// Aviso a la app: sube `revision` cuando hay datos nuevos en la base.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct News {
    pub revision: u64,
    pub error: Option<String>,
}

fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

fn position(r: Role) -> &'static str {
    ["top", "jungle", "mid", "adc", "support"][r.index()]
}

/// `MissFortune` -> `MISS_FORTUNE`, `JarvanIV` -> `JARVAN_IV`.
fn api_name(key: &str) -> String {
    let mut out = String::new();
    let mut lower = false;
    for c in key.chars() {
        if c.is_uppercase() && lower {
            out.push('_');
        }
        lower = c.is_lowercase();
        out.extend(c.to_uppercase());
    }
    out
}

/// Encuentra al campeón por su nombre en inglés, sin signos ni espacios.
fn champion_id(catalog: &Catalog, name: &str) -> Option<ChampionId> {
    let plain = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect::<String>();
    let name = plain(name);
    let all = || catalog.champions.values().map(|c| (c.id, plain(&c.key), plain(&c.name)));
    all().find(|(_, key, local)| *key == name || *local == name)
        // «Nunu & Willump» y «Renata Glasc» tienen una clave más corta.
        .or_else(|| all().find(|(_, key, _)| key.len() >= 4 && name.starts_with(key.as_str())))
        .map(|c| c.0)
}

fn num(v: &Value) -> Option<u32> {
    v.as_u64().and_then(|n| n.try_into().ok())
}
fn nums(v: &Value) -> Vec<u32> {
    v.as_array().into_iter().flatten().filter_map(num).collect()
}
fn list(v: &Value) -> impl Iterator<Item = &Value> {
    v.as_array().into_iter().flatten()
}

pub(crate) struct Opgg {
    http: reqwest::Client,
    url: String,
}

impl Opgg {
    pub fn new(base: Option<String>) -> Result<Self, Error> {
        let http = reqwest::Client::builder().timeout(Duration::from_secs(20)).https_only(base.is_none()).build()?;
        Ok(Self { http, url: base.unwrap_or_else(|| URL.into()) })
    }

    async fn call(&self, tool: &str, arguments: Value) -> Result<Value, Error> {
        let body = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": tool, "arguments": arguments}});
        let res = self.http.post(&self.url).header("Accept", "application/json, text/event-stream").json(&body).send().await?;
        if !res.status().is_success() {
            return Err(Error::Status(res.status().as_u16()));
        }
        let raw = res.text().await?;
        // El transporte permite responder como JSON o como evento.
        let raw = if raw.trim_start().starts_with('{') { raw.as_str() } else { raw.lines().filter_map(|l| l.strip_prefix("data:")).next_back().unwrap_or("") };
        let v: Value = serde_json::from_str(raw.trim()).map_err(|_| Error::Format)?;
        if v.get("error").is_some() || v["result"]["isError"] == true {
            return Err(Error::Refused);
        }
        text::parse(v["result"]["content"][0]["text"].as_str().ok_or(Error::Format)?).ok_or(Error::Format)
    }

    /// Partidas y victorias de todos los campeones por rol, en una consulta.
    pub async fn lanes(&self, catalog: &Catalog) -> Result<Vec<Global>, Error> {
        let fields: Vec<_> = Role::ALL.iter().map(|r| format!("data.positions.{}[].{{champion,play,win}}", position(*r))).collect();
        let v = self.call("lol_list_lane_meta_champions", json!({"position": "all", "desired_output_fields": fields})).await?;
        let mut out = vec![];
        for role in Role::ALL {
            for row in list(&v["data"]["positions"][position(role)]) {
                let id = row["champion"].as_str().and_then(|n| champion_id(catalog, n));
                if let (Some(champion), Some(games), Some(wins)) = (id, num(&row["play"]), num(&row["win"])) {
                    out.push(Global { champion, role: Some(role), games, wins, ..Default::default() });
                }
            }
        }
        // Una lista corta borraría datos buenos: mejor conservar la anterior.
        if out.len() < 50 { Err(Error::Format) } else { Ok(out) }
    }

    /// Completa rivales, compañeros y build de un campeón en un rol.
    pub async fn detail(&self, catalog: &Catalog, g: &mut Global) -> Result<(), Error> {
        let (champ, role) = catalog.champions.get(&g.champion).zip(g.role).ok_or(Error::Refused)?;
        let mut fields: Vec<String> = ["boots", "core_items", "starter_items", "fourth_items[]", "fifth_items[]", "summoner_spells"]
            .iter().map(|f| format!("data.{f}.{{ids[],play,win}}")).collect();
        fields.push("data.runes.{play,win,primary_page_id,primary_rune_ids[],secondary_page_id,secondary_rune_ids[],stat_mod_ids[]}".into());
        fields.push("data.skills.{order[],play,win}".into());
        fields.extend(["weak", "strong"].map(|f| format!("data.{f}_counters[].{{champion_id,play,win,my_win_rate}}")));
        let others = || Role::ALL.into_iter().filter(move |r| *r != role);
        fields.extend(others().map(|r| format!("data.synergies.{}[].{{synergy_champion_id,play,win}}", position(r))));
        let v = self.call("lol_get_champion_analysis", json!({
            "game_mode": "ranked", "champion": api_name(&champ.key), "position": position(role), "desired_output_fields": fields,
        })).await?;
        let d = v.get("data").filter(|d| d.is_object()).ok_or(Error::Format)?;

        let known = |id: &u32| catalog.champions.contains_key(id);
        g.versus = ["weak_counters", "strong_counters"].iter().flat_map(|k| list(&d[*k]))
            .filter_map(|c| Some((num(&c["champion_id"]).filter(known)?, num(&c["play"])?, num(&c["win"])?))).collect();
        g.with = others().flat_map(|r| list(&d["synergies"][position(r)])
            .filter_map(move |c| Some((num(&c["synergy_champion_id"])?, r, num(&c["play"])?, num(&c["win"])?))))
            .filter(|c| known(&c.0)).collect();
        g.build = build(catalog, g.champion, role, d);
        Ok(())
    }
}

fn build(catalog: &Catalog, champion: ChampionId, role: Role, d: &Value) -> Option<Build> {
    let r = &d["runes"];
    let runes = Runes {
        primary_style: num(&r["primary_page_id"])?, sub_style: num(&r["secondary_page_id"])?,
        perks: ["primary_rune_ids", "secondary_rune_ids", "stat_mod_ids"].iter().flat_map(|k| nums(&r[*k])).collect(),
    };
    let items = |v: &Value| nums(&v["ids"]).into_iter().map(normalize_item).filter(|i| catalog.items.contains_key(i)).collect::<Vec<_>>();
    let is_boots = |i: &u32| catalog.items[i].kind == ItemKind::Boots;
    let core: Vec<u32> = items(&d["core_items"]).into_iter().filter(|i| !is_boots(i)).collect();
    let mut situational: Vec<u32> = vec![];
    for i in ["fourth_items", "fifth_items"].iter().flat_map(|k| list(&d[*k])).flat_map(items) {
        if !core.contains(&i) && !situational.contains(&i) && !is_boots(&i) {
            situational.push(i);
        }
    }
    situational.truncate(6);
    let spells: [u32; 2] = nums(&d["summoner_spells"]["ids"]).try_into().ok()?;
    let b = Build {
        title: "OP.GG".into(), champion, role: Some(role), runes, spells,
        starter: items(&d["starter_items"]), boots: items(&d["boots"]).first().copied(), core, situational,
        skills: list(&d["skills"]["order"]).filter_map(|k| ["Q", "W", "E", "R"].iter().position(|x| k == x)).map(|i| i as u8 + 1).collect(),
        games: num(&r["play"]).unwrap_or(0), wins: num(&r["win"]).unwrap_or(0),
        ..Default::default()
    };
    (catalog.has_runes(&b.runes) && !b.core.is_empty()).then_some(b)
}

#[derive(Debug, PartialEq)]
enum Job {
    List,
    /// `true` si alguien lo está esperando en pantalla.
    Detail(Seat, bool),
}

fn stale(g: &Global, patch: &str, now: i64) -> bool {
    g.patch != patch || now - g.at >= DETAIL_AGE
}

/// Si lo pedido en pantalla hace falta descargarlo.
fn missing(db: &Db, seat: Seat, patch: &str, now: i64) -> Result<bool, data::Error> {
    Ok(db.global(seat.0, seat.1)?.is_none_or(|g| stale(&g, patch, now)))
}

fn next_job(db: &Db, patch: &str, c: &Control, queue: &mut VecDeque<Seat>, now: i64) -> Result<Option<Job>, data::Error> {
    let listed = db.setting("global_list")?.and_then(|s| { let (p, t) = s.split_once('|')?; Some(p == patch && now - t.parse::<i64>().ok()? < LIST_AGE) });
    if listed != Some(true) {
        return Ok(Some(Job::List));
    }
    while let Some(seat) = queue.front() {
        if missing(db, *seat, patch, now)? {
            return Ok(Some(Job::Detail(*seat, true)));
        }
        queue.pop_front();
    }
    // Primero tus campeones, luego tu rol, luego lo más jugado.
    let best = db.globals()?.into_iter().filter(|g| g.games > 0 && stale(g, patch, now))
        .max_by_key(|g| (c.pool.contains(&g.champion), g.role == c.role, g.games));
    Ok(best.and_then(|g| Some(Job::Detail((g.champion, g.role?), false))))
}

async fn work(api: &Opgg, db: &Mutex<Db>, catalog: &Catalog, job: &Job) -> Result<(), Error> {
    let patch = catalog.patch();
    match job {
        Job::List => {
            let l = api.lanes(catalog).await?;
            let mut db = db.lock().unwrap();
            db.save_global_list(&l)?;
            db.set_setting("global_list", &format!("{patch}|{}", now()))?;
        }
        Job::Detail((champion, role), _) => {
            let old = db.lock().unwrap().global(*champion, *role)?;
            let mut g = old.unwrap_or_else(|| Global { champion: *champion, role: Some(*role), ..Default::default() });
            let result = api.detail(catalog, &mut g).await;
            // Lo que no existe o no se entiende también se anota, para no
            // pedirlo en bucle; se conserva el detalle anterior.
            if matches!(result, Ok(()) | Err(Error::Refused | Error::Format)) {
                (g.at, g.patch) = (now(), patch);
                db.lock().unwrap().save_global(&g)?;
            }
            result?;
        }
    }
    Ok(())
}

/// Bucle de fondo. `wanted` recibe lo que se está mirando, que va primero.
pub async fn run(db: Arc<Mutex<Db>>, catalog: Arc<Catalog>, mut control: watch::Receiver<Control>, mut wanted: mpsc::UnboundedReceiver<Seat>, news: watch::Sender<News>) {
    let Ok(api) = Opgg::new(control.borrow().base.clone()) else { return };
    let patch = catalog.patch();
    let mut queue = VecDeque::new();
    let (mut fails, mut odd, mut unseen) = (0u32, 0u32, 0u32);
    loop {
        let c = control.borrow_and_update().clone();
        while let Ok(s) = wanted.try_recv() {
            queue.push_back(s);
        }
        if !c.global || c.in_game {
            if control.changed().await.is_err() {
                return;
            }
            continue;
        }
        let job = next_job(&db.lock().unwrap(), &patch, &c, &mut queue, now());
        let wait = match job {
            Ok(Some(job)) => {
                let result = tokio::select! {
                    r = work(&api, &db, &catalog, &job) => r,
                    r = control.changed() => { if r.is_err() { return; } continue; }
                };
                let error = result.as_ref().err().map(ToString::to_string);
                let single = matches!(job, Job::Detail(..));
                let wait = match &result {
                    Ok(()) => { (fails, odd) = (0, 0); None }
                    // Un campeón suelto sin datos no es un fallo del servicio.
                    Err(Error::Refused | Error::Format) if single && odd < 3 => { odd += 1; None }
                    Err(Error::Status(403 | 429) | Error::Refused | Error::Format) => Some(Duration::from_secs(3600)),
                    Err(_) => { fails += 1; Some(Duration::from_secs((30u64 << fails.min(7)).min(3600))) }
                };
                unseen += 1;
                let urgent = !matches!(job, Job::Detail(_, false));
                let fresh = result.is_ok() && (urgent || unseen >= BATCH);
                if fresh {
                    unseen = 0;
                }
                let error = wait.and(error);
                news.send_if_modified(|n| {
                    let changed = fresh || n.error != error;
                    n.revision += u64::from(fresh);
                    n.error = error;
                    changed
                });
                wait.unwrap_or(if urgent { URGENT_PACE } else { PACE })
            }
            Ok(None) => {
                if std::mem::take(&mut unseen) > 0 {
                    news.send_modify(|n| n.revision += 1);
                }
                Duration::from_secs(900)
            }
            Err(e) => {
                news.send_modify(|n| n.error = Some(Error::from(e).to_string()));
                Duration::from_secs(60)
            }
        };
        // Tras un fallo se respeta la espera aunque pidan algo; si no, lo
        // pedido adelanta a la cola de fondo.
        let resume = tokio::time::Instant::now() + wait;
        let calm = news.borrow().error.is_none();
        let mut early = false;
        loop {
            tokio::select! {
                _ = tokio::time::sleep_until(resume) => break,
                s = wanted.recv() => match s {
                    // Lo ya descargado no debe acelerar la cola de fondo.
                    Some(s) => if missing(&db.lock().unwrap(), s, &patch, now()).unwrap_or(false) {
                        queue.push_back(s);
                        if calm { early = true; break; }
                    },
                    None => return,
                },
                r = control.changed() => match r { Ok(()) if calm => break, Ok(()) => {}, Err(_) => return },
            }
        }
        if early {
            tokio::time::sleep(URGENT_PACE).await;
        }
    }
}

#[cfg(test)]
mod tests;
