use collector::{Control, News};
use data::Db;
use engine::{Base, Engine, Options, Personal, Profile, Seat, Stats};
use lcu::Lcu;
use model::*;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter};
use tokio::sync::{mpsc, watch};

const KEY_SERVICE: &str = "Draftero";
const KEY_USER: &str = "riot-api";
/// Por debajo no se muestra build de tus datos si hay de OP.GG; y desde cuántas va primero.
const FEW_SAMPLES: usize = 20;
const SOLID_SAMPLES: usize = 200;

#[derive(Default)]
struct Live {
    draft: Draft,
    client: Option<Lcu>,
    mastery: Vec<(u32, u32)>,
    pickable: Vec<u32>,
    settings: Settings,
    role_override: Option<Role>,
    status: CollectorStatus,
    global: GlobalStatus,
    stats: Arc<Stats>,
    loaded_matches: u32,
    catalog: Arc<Catalog>,
    boot_error: Option<String>,
}

pub struct App {
    pub dir: PathBuf,
    pub handle: AppHandle,
    pub db: Mutex<Db>,
    pub control: watch::Sender<Control>,
    pub lol_dir: Arc<RwLock<Option<PathBuf>>>,
    /// Avisa a la descarga de OP.GG de lo que se está mirando.
    pub wanted: mpsc::UnboundedSender<Seat>,
    live: Mutex<Live>,
    last: Mutex<Snapshot>,
}

fn text(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn key_entry() -> Result<keyring::Entry, String> {
    keyring::Entry::new(KEY_SERVICE, KEY_USER).map_err(text)
}

impl App {
    pub fn open(dir: PathBuf, handle: AppHandle, wanted: mpsc::UnboundedSender<Seat>) -> Result<App, Box<dyn std::error::Error>> {
        let db = Db::open(&dir.join("draftero.sqlite"))?;
        let settings = db.setting("settings")?.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        let app = App {
            dir, handle, wanted, db: Mutex::new(db), control: watch::channel(Control::default()).0, lol_dir: Arc::default(),
            live: Mutex::new(Live { settings, ..Default::default() }), last: Mutex::default(),
        };
        app.apply_settings();
        app.control.send_modify(|c| c.key = key_entry().ok().and_then(|e| e.get_password().ok()));
        Ok(app)
    }

    pub fn second_connection(&self) -> Result<Arc<Mutex<Db>>, String> {
        let mut db = Db::open(&self.dir.join("draftero.sqlite")).map_err(text)?;
        let patches = self.patches();
        // Un catálogo con parche raro no debe vaciar la base.
        if patches[0].contains('.') {
            let _ = db.prune(&patches);
        }
        Ok(Arc::new(Mutex::new(db)))
    }

    /// Parche actual y anterior. En el primero de la temporada se supone que
    /// la anterior terminó en el .24, como en 2025 y 2026.
    pub fn patches(&self) -> [String; 2] {
        let now = self.live.lock().unwrap().catalog.patch();
        let before = now.split_once('.').and_then(|(a, b)| Some((a, b.parse::<u32>().ok()?))).map(|(a, b)| {
            if b > 1 { format!("{a}.{}", b - 1) } else { format!("{}.24", a.parse::<u32>().unwrap_or(1).saturating_sub(1)) }
        }).unwrap_or_default();
        [now, before]
    }

    // --- Cambios de estado ---

    pub fn set_boot_error(&self, e: String) {
        self.live.lock().unwrap().boot_error = Some(e);
        let _ = self.handle.emit("boot", ());
    }
    pub fn set_catalog(&self, c: Arc<Catalog>) {
        let mut l = self.live.lock().unwrap();
        l.catalog = c;
        l.boot_error = None;
    }
    pub fn boot(&self) -> (Option<Catalog>, Option<String>, Settings, bool) {
        let l = self.live.lock().unwrap();
        let catalog = (!l.catalog.champions.is_empty()).then(|| (*l.catalog).clone());
        (catalog, l.boot_error.clone(), l.settings.clone(), self.control.borrow().key.is_some())
    }
    pub fn catalog(&self) -> Arc<Catalog> {
        self.live.lock().unwrap().catalog.clone()
    }
    pub fn client(&self) -> Option<Lcu> {
        self.live.lock().unwrap().client.clone()
    }
    pub fn flash_on_f(&self) -> bool {
        self.live.lock().unwrap().settings.flash_on_f
    }
    pub fn set_client(&self, c: Option<Lcu>, mastery: Vec<(u32, u32)>) {
        let mut l = self.live.lock().unwrap();
        l.client = c;
        l.mastery = mastery;
    }
    pub fn needs_pickable(&self) -> bool {
        self.live.lock().unwrap().pickable.is_empty()
    }
    pub fn set_pickable(&self, ids: Vec<u32>) {
        self.live.lock().unwrap().pickable = ids;
    }
    pub fn set_draft(&self, d: Draft) {
        let in_game = d.phase == Phase::InGame;
        {
            let mut l = self.live.lock().unwrap();
            if matches!(d.phase, Phase::Idle | Phase::Offline | Phase::InGame) {
                l.pickable.clear();
                l.role_override = None;
            }
            l.draft = d;
        }
        self.control.send_if_modified(|c| std::mem::replace(&mut c.in_game, in_game) != in_game);
    }
    pub fn set_role(&self, r: Option<Role>) {
        self.live.lock().unwrap().role_override = r;
    }

    /// `true` si hay bastantes partidas nuevas para recalcular estadísticas.
    pub fn set_status(&self, s: CollectorStatus) -> bool {
        let mut l = self.live.lock().unwrap();
        let grown = s.matches.saturating_sub(l.loaded_matches);
        l.status = s;
        grown >= (l.loaded_matches / 10).clamp(25, 500)
    }

    pub fn set_news(&self, n: &News) {
        self.live.lock().unwrap().global.error = n.error.clone();
    }

    pub fn finished(&self, g: lcu::LastGame) {
        let at = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
        let game = PlayedGame { id: g.game_id, champion: g.champion, role: g.role, win: g.win, note: String::new(), at };
        if self.db.lock().unwrap().add_game(&game).is_ok() {
            let _ = self.handle.emit("history", ());
        }
    }

    /// `true` si hay que releer los datos porque cambió la fuente.
    pub fn save_settings(&self, s: Settings) -> Result<bool, String> {
        self.db.lock().unwrap().set_setting("settings", &serde_json::to_string(&s).map_err(text)?).map_err(text)?;
        let old = std::mem::replace(&mut self.live.lock().unwrap().settings, s.clone());
        self.apply_settings();
        Ok(old.global != s.global)
    }

    fn apply_settings(&self) {
        let s = self.live.lock().unwrap().settings.clone();
        let dir = s.lol_dir.trim();
        *self.lol_dir.write().unwrap() = (!dir.is_empty()).then(|| PathBuf::from(dir));
        self.control.send_modify(|c| {
            c.enabled = s.collect;
            c.platforms = s.platforms.iter().filter(|p| ["LA1", "LA2"].contains(&p.as_str())).cloned().collect();
            c.pool = s.pool.iter().copied().collect();
            c.global = s.global;
            c.role = s.role;
        });
    }

    /// La clave va al Administrador de credenciales y nunca vuelve a la interfaz.
    pub fn set_key(&self, key: Option<String>) -> Result<(), String> {
        match &key {
            Some(k) => key_entry()?.set_password(k).map_err(text)?,
            None => match key_entry()?.delete_credential() {
                Ok(()) | Err(keyring::Error::NoEntry) => {}
                Err(e) => return Err(text(e)),
            },
        }
        self.db.lock().unwrap().forget_players().map_err(text)?;
        self.control.send_modify(|c| c.key = key);
        Ok(())
    }

    // --- Cálculo ---

    pub fn snapshot(&self) -> Snapshot {
        self.last.lock().unwrap().clone()
    }

    /// Recalcula y avisa a la interfaz. `reload` relee las partidas del disco.
    pub async fn refresh(self: &Arc<Self>, reload: bool) {
        let me = self.clone();
        let _ = tauri::async_runtime::spawn_blocking(move || {
            if reload {
                let patches = me.patches();
                let on = me.live.lock().unwrap().settings.global;
                let (loaded, world) = {
                    let db = me.db.lock().unwrap();
                    (db.stats(&patches), if on { db.globals().unwrap_or_default() } else { vec![] })
                };
                if let Ok(mut s) = loaded {
                    s.base = Base::new(&world);
                    let mut l = me.live.lock().unwrap();
                    let listed = || world.iter().filter(|g| g.games > 0);
                    l.global.seats = listed().count() as u32;
                    l.global.detailed = listed().filter(|g| g.at > 0).count() as u32;
                    l.loaded_matches = s.matches;
                    l.stats = Arc::new(s);
                }
            }
            let snap = me.compute();
            let changed = std::mem::replace(&mut *me.last.lock().unwrap(), snap.clone()) != snap;
            if changed {
                let _ = me.handle.emit("snapshot", snap);
            }
        }).await;
    }

    fn profile(&self) -> Profile {
        let games = self.db.lock().unwrap().games().unwrap_or_default();
        let l = self.live.lock().unwrap();
        let mut p = Profile { pool: l.settings.pool.iter().copied().collect(), ..Default::default() };
        for (id, points) in &l.mastery {
            p.history.insert(*id, Personal { mastery_points: *points, ..Default::default() });
        }
        for g in games {
            let h = p.history.entry(g.champion).or_default();
            h.games += 1;
            h.wins += u32::from(g.win);
        }
        p
    }

    fn compute(&self) -> Snapshot {
        let profile = self.profile();
        let (mut draft, stats, catalog, settings, status, global, pickable, manual) = {
            let l = self.live.lock().unwrap();
            (l.draft.clone(), l.stats.clone(), l.catalog.clone(), l.settings.clone(), l.status.clone(), l.global.clone(), l.pickable.clone(), l.role_override)
        };
        let role = manual.or(draft.my_role).or(settings.role);
        let mut out = Snapshot { role, collector: status, global, patch: catalog.patch(), ..Default::default() };
        let selecting = matches!(draft.phase, Phase::Planning | Phase::Ban | Phase::Pick | Phase::Finalization);
        if draft.phase == Phase::Idle || (selecting && draft.supported) {
            let mut view = draft.clone();
            view.my_role = role;
            let engine = Engine { stats: &stats, champions: &catalog.champions, profile: &profile };
            let mine = draft.me().and_then(|m| m.champion);
            if draft.locked_champion().is_none() {
                let available = (!pickable.is_empty()).then(|| pickable.into_iter().collect());
                out.picks = engine.suggest_picks(&view, &Options { limit: 5, only_pool: settings.only_pool, available });
                if draft.phase != Phase::Pick {
                    out.bans = engine.suggest_bans(&view, 5);
                }
            }
            if let (Some(c), Some(r)) = (mine, role) {
                out.mine = engine.evaluate(&view, c);
                let enemies: Vec<_> = draft.enemies.iter().filter_map(|e| e.champion.map(|c| (c, None))).collect();
                out.builds = self.builds(c, r, &stats.assign_roles(&enemies), &catalog);
            }
        }
        draft.my_role = role;
        out.draft = draft;
        out
    }

    /// Build de OP.GG, si la fuente está activa y el parche no la dejó vieja.
    fn world_build(&self, db: &Db, champion: ChampionId, role: Role, catalog: &Catalog) -> Option<Build> {
        if !self.live.lock().unwrap().settings.global {
            return None;
        }
        let _ = self.wanted.send((champion, role));
        let mut b = db.global(champion, role).ok()??.build?;
        for list in [&mut b.starter, &mut b.core, &mut b.situational] {
            list.retain(|i| catalog.items.contains_key(i));
        }
        b.boots = b.boots.filter(|i| catalog.items.contains_key(i));
        catalog.has_runes(&b.runes).then_some(b)
    }

    fn builds(&self, champion: ChampionId, role: Role, enemies: &[engine::Seat], catalog: &Catalog) -> Vec<Build> {
        let patches = self.patches();
        let db = self.db.lock().unwrap();
        let mut samples = db.samples(champion, role, &patches).unwrap_or_default();
        // El parche anterior puede traer runas u objetos ya retirados.
        samples.retain(|s| catalog.has_runes(&s.runes));
        for s in &mut samples {
            s.items.retain(|i| catalog.items.get(i).is_some_and(|x| x.kind == ItemKind::Completed));
            s.starter.retain(|i| catalog.items.contains_key(i));
            s.boots = s.boots.filter(|b| catalog.items.contains_key(b));
        }
        let mut out = engine::builds(champion, role, &samples, enemies, &catalog.champions);
        if let Some(b) = self.world_build(&db, champion, role, catalog) {
            // Con pocas partidas propias la build propia es casi ruido.
            if samples.len() < FEW_SAMPLES { out.clear(); }
            let place = if samples.len() < SOLID_SAMPLES { 0 } else { out.len().min(1) };
            out.insert(place, b);
        }
        out.extend(db.custom_builds(Some(champion)).unwrap_or_default());
        out
    }

    pub fn champion(&self, champion: ChampionId, role: Role) -> ChampionDetail {
        let profile = self.profile();
        let (stats, catalog) = { let l = self.live.lock().unwrap(); (l.stats.clone(), l.catalog.clone()) };
        let engine = Engine { stats: &stats, champions: &catalog.champions, profile: &profile };
        let (good, bad) = engine.matchups((champion, role), 5);
        ChampionDetail {
            games: stats.games((champion, role)).round() as u32,
            win_rate: engine.win_rate((champion, role)), good, bad,
            builds: self.builds(champion, role, &[], &catalog),
        }
    }
}
