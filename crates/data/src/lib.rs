//! Base local. No guarda nombres; el único identificador ajeno es el código
//! opaco necesario para pedir partidas, y se borra cuando deja de hacer falta.
use engine::{Sample, Seat, Stats, TeamLine};
use model::*;
use rusqlite::{params, Connection, OptionalExtension};
use std::path::Path;

pub use rusqlite::Error;
pub type Result<T> = std::result::Result<T, Error>;

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS match(
  id TEXT PRIMARY KEY, patch TEXT NOT NULL, created INTEGER NOT NULL, blue_win INTEGER NOT NULL) WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS match_patch ON match(patch);
CREATE TABLE IF NOT EXISTS part(
  match_id TEXT NOT NULL, team INTEGER NOT NULL, role INTEGER NOT NULL, champion INTEGER NOT NULL,
  spell1 INTEGER NOT NULL, spell2 INTEGER NOT NULL, style INTEGER NOT NULL, sub INTEGER NOT NULL, perks TEXT NOT NULL,
  items TEXT NOT NULL, ordered INTEGER NOT NULL, boots INTEGER NOT NULL, starter TEXT NOT NULL, skills TEXT NOT NULL,
  PRIMARY KEY(match_id, team, role)) WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS part_champion ON part(champion, role);
CREATE TABLE IF NOT EXISTS player(puuid TEXT PRIMARY KEY, platform TEXT NOT NULL, checked INTEGER NOT NULL DEFAULT 0) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS pending(id TEXT PRIMARY KEY, done INTEGER NOT NULL DEFAULT 0) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS setting(key TEXT PRIMARY KEY, value TEXT NOT NULL) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS build(id INTEGER PRIMARY KEY, champion INTEGER NOT NULL, json TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS game(id INTEGER PRIMARY KEY, champion INTEGER NOT NULL, role INTEGER, win INTEGER NOT NULL,
  note TEXT NOT NULL DEFAULT '', at INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS global(champion INTEGER NOT NULL, role INTEGER NOT NULL, json TEXT NOT NULL, PRIMARY KEY(champion, role)) WITHOUT ROWID;
PRAGMA user_version = 1;";

/// Límite de jugadores en cola: suficiente para no repetir y sin crecer sin fin.
const MAX_PLAYERS: i64 = 5000;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Part {
    pub team: u8,
    pub role: Option<Role>,
    pub champion: ChampionId,
    pub spells: [u32; 2],
    pub runes: Runes,
    pub items: Vec<u32>,
    pub ordered: bool,
    pub boots: Option<u32>,
    pub starter: Vec<u32>,
    pub skills: Vec<u8>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MatchRow {
    pub id: String,
    pub patch: String,
    pub created: i64,
    pub blue_win: bool,
    pub parts: Vec<Part>,
}

pub struct Db {
    c: Connection,
}

fn csv<T: ToString>(v: &[T]) -> String {
    v.iter().map(T::to_string).collect::<Vec<_>>().join(",")
}
fn uncsv<T: std::str::FromStr>(s: &str) -> Vec<T> {
    s.split(',').filter_map(|x| x.parse().ok()).collect()
}
fn role(i: i64) -> Option<Role> {
    Role::ALL.get(usize::try_from(i).ok()?).copied()
}
/// El parche anterior pesa menos: aporta muestra sin tapar los cambios nuevos.
fn weight(patch: &str, current: &str) -> f64 {
    if patch == current { 1.0 } else { 0.4 }
}

impl Db {
    pub fn open(path: &Path) -> Result<Db> {
        Self::init(Connection::open(path)?)
    }
    pub fn memory() -> Result<Db> {
        Self::init(Connection::open_in_memory()?)
    }
    fn init(c: Connection) -> Result<Db> {
        c.busy_timeout(std::time::Duration::from_secs(5))?;
        // WAL deja leer sugerencias mientras el recolector escribe.
        c.pragma_update(None, "journal_mode", "WAL")?;
        c.pragma_update(None, "synchronous", "NORMAL")?;
        c.execute_batch(SCHEMA)?;
        Ok(Db { c })
    }

    // --- Partidas ---

    pub fn insert_match(&mut self, m: &MatchRow) -> Result<()> {
        let t = self.c.transaction()?;
        t.execute("INSERT OR REPLACE INTO match VALUES(?,?,?,?)", params![m.id, m.patch, m.created, m.blue_win])?;
        for p in &m.parts {
            let Some(r) = p.role else { continue };
            t.execute("INSERT OR REPLACE INTO part VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?)", params![
                m.id, p.team, r.index() as i64, p.champion, p.spells[0], p.spells[1], p.runes.primary_style, p.runes.sub_style,
                csv(&p.runes.perks), csv(&p.items), p.ordered, p.boots.unwrap_or(0), csv(&p.starter), csv(&p.skills)])?;
        }
        t.commit()
    }

    pub fn match_count(&self, patches: &[String; 2]) -> Result<u32> {
        self.c.query_row("SELECT count(*) FROM match WHERE patch IN (?,?)", params![patches[0], patches[1]], |r| r.get(0))
    }

    /// Alineaciones en orden cronológico: (azul, rojo, ganó azul, peso).
    pub fn lineups(&self, patches: &[String; 2]) -> Result<Vec<([TeamLine; 2], f64)>> {
        let mut q = self.c.prepare("SELECT m.id, m.patch, m.blue_win, p.team, p.role, p.champion FROM match m JOIN part p ON p.match_id = m.id
            WHERE m.patch IN (?,?) ORDER BY m.created, m.id")?;
        let mut rows = q.query(params![patches[0], patches[1]])?;
        let mut out: Vec<([TeamLine; 2], f64)> = vec![];
        let mut last = String::new();
        while let Some(r) = rows.next()? {
            let id: String = r.get(0)?;
            if id != last {
                let win: bool = r.get(2)?;
                let team = |win| TeamLine { seats: Vec::with_capacity(5), win };
                out.push(([team(win), team(!win)], weight(&r.get::<_, String>(1)?, &patches[0])));
                last = id;
            }
            if let (Some((teams, _)), Some(role)) = (out.last_mut(), role(r.get(4)?)) {
                teams[usize::from(r.get::<_, u8>(3)?.min(1))].seats.push((r.get(5)?, role));
            }
        }
        Ok(out)
    }

    pub fn stats(&self, patches: &[String; 2]) -> Result<Stats> {
        let mut s = Stats::default();
        for (teams, w) in self.lineups(patches)? {
            s.add_match(&teams, w);
        }
        Ok(s)
    }

    pub fn samples(&self, champion: ChampionId, r: Role, patches: &[String; 2]) -> Result<Vec<Sample>> {
        let mut q = self.c.prepare_cached("SELECT m.patch, m.blue_win, p.team, p.spell1, p.spell2, p.style, p.sub, p.perks, p.items, p.ordered, p.boots,
              p.starter, p.skills, (SELECT group_concat(e.champion || ':' || e.role) FROM part e WHERE e.match_id = p.match_id AND e.team <> p.team)
            FROM part p JOIN match m ON m.id = p.match_id
            WHERE p.champion = ? AND p.role = ? AND m.patch IN (?,?) ORDER BY m.created DESC LIMIT 3000")?;
        let rows = q.query_map(params![champion, r.index() as i64, patches[0], patches[1]], |x| {
            let (blue, team): (bool, u8) = (x.get(1)?, x.get(2)?);
            let enemies: String = x.get::<_, Option<String>>(13)?.unwrap_or_default();
            Ok(Sample {
                win: blue == (team == 0),
                weight: weight(&x.get::<_, String>(0)?, &patches[0]),
                spells: [x.get(3)?, x.get(4)?],
                runes: Runes { primary_style: x.get(5)?, sub_style: x.get(6)?, perks: uncsv(&x.get::<_, String>(7)?) },
                items: uncsv(&x.get::<_, String>(8)?),
                ordered: x.get(9)?,
                boots: Some(x.get(10)?).filter(|b| *b != 0),
                starter: uncsv(&x.get::<_, String>(11)?),
                skills: uncsv(&x.get::<_, String>(12)?),
                enemies: enemies.split(',').filter_map(|e| -> Option<Seat> {
                    let (c, r) = e.split_once(':')?;
                    Some((c.parse().ok()?, role(r.parse().ok()?)?))
                }).collect(),
            })
        })?;
        rows.collect()
    }

    /// Borra partidas de parches que ya no se usan.
    pub fn prune(&mut self, patches: &[String; 2]) -> Result<usize> {
        let t = self.c.transaction()?;
        t.execute("DELETE FROM part WHERE match_id IN (SELECT id FROM match WHERE patch NOT IN (?,?))", params![patches[0], patches[1]])?;
        let n = t.execute("DELETE FROM match WHERE patch NOT IN (?,?)", params![patches[0], patches[1]])?;
        t.commit()?;
        Ok(n)
    }

    // --- Cola del recolector ---

    pub fn add_players<'a>(&mut self, platform: &str, puuids: impl Iterator<Item = &'a str>) -> Result<()> {
        let room = MAX_PLAYERS - self.c.query_row("SELECT count(*) FROM player", [], |r| r.get::<_, i64>(0))?;
        let t = self.c.transaction()?;
        for p in puuids.take(room.max(0) as usize) {
            t.execute("INSERT OR IGNORE INTO player(puuid, platform) VALUES(?,?)", params![p, platform])?;
        }
        t.commit()
    }

    /// Siguiente jugador no revisado desde `before`; lo marca como revisado.
    pub fn next_player(&self, platforms: &[String], now: i64, before: i64) -> Result<Option<String>> {
        let list = serde_json::to_string(platforms).unwrap_or_default();
        let p: Option<String> = self.c.query_row(
            "SELECT puuid FROM player WHERE checked < ? AND platform IN (SELECT value FROM json_each(?)) ORDER BY checked, puuid LIMIT 1",
            params![before, list], |r| r.get(0)).optional()?;
        if let Some(p) = &p {
            self.c.execute("UPDATE player SET checked = ? WHERE puuid = ?", params![now, p])?;
        }
        Ok(p)
    }

    pub fn add_pending(&mut self, ids: &[String]) -> Result<()> {
        let t = self.c.transaction()?;
        for id in ids {
            t.execute("INSERT OR IGNORE INTO pending(id) SELECT ? WHERE NOT EXISTS(SELECT 1 FROM match WHERE id = ?)", params![id, id])?;
        }
        t.commit()
    }
    pub fn next_pending(&self) -> Result<Option<String>> {
        self.c.query_row("SELECT id FROM pending WHERE done = 0 ORDER BY id DESC LIMIT 1", [], |r| r.get(0)).optional()
    }
    /// Se conserva el id para no volver a pedir partidas ya descartadas.
    pub fn finish_pending(&self, id: &str) -> Result<()> {
        self.c.execute("UPDATE pending SET done = 1 WHERE id = ?", [id]).map(|_| ())
    }
    /// Los códigos de jugador dependen de la clave: con otra clave no sirven.
    pub fn forget_players(&self) -> Result<()> {
        self.c.execute("DELETE FROM player", []).map(|_| ())
    }

    // --- Referencia de OP.GG ---

    pub fn globals(&self) -> Result<Vec<Global>> {
        let mut q = self.c.prepare_cached("SELECT json FROM global ORDER BY champion, role")?;
        let rows = q.query_map([], |r| r.get::<_, String>(0))?;
        // Una fila ilegible se ignora: se volverá a descargar.
        Ok(rows.collect::<Result<Vec<_>>>()?.iter().filter_map(|j| serde_json::from_str(j).ok()).collect())
    }
    pub fn global(&self, champion: ChampionId, r: Role) -> Result<Option<Global>> {
        let json: Option<String> = self.c.query_row("SELECT json FROM global WHERE champion = ? AND role = ?", params![champion, r.index() as i64], |x| x.get(0)).optional()?;
        Ok(json.and_then(|j| serde_json::from_str(&j).ok()))
    }
    pub fn save_global(&self, g: &Global) -> Result<()> {
        let Some(r) = g.role else { return Ok(()) };
        let json = serde_json::to_string(g).map_err(|e| rusqlite::Error::ToSqlConversionFailure(e.into()))?;
        self.c.execute("INSERT OR REPLACE INTO global VALUES(?,?,?)", params![g.champion, r.index() as i64, json]).map(|_| ())
    }
    /// Actualiza partidas y victorias de todos los roles sin perder el detalle.
    pub fn save_global_list(&mut self, list: &[Global]) -> Result<()> {
        let mut all: std::collections::BTreeMap<_, _> = self.globals()?.into_iter().map(|g| ((g.champion, g.role), Global { games: 0, wins: 0, ..g })).collect();
        for g in list {
            let e = all.entry((g.champion, g.role)).or_insert_with(|| Global { champion: g.champion, role: g.role, ..Default::default() });
            (e.games, e.wins) = (g.games, g.wins);
        }
        self.c.execute_batch("BEGIN")?;
        let done = all.values().try_for_each(|g| self.save_global(g));
        self.c.execute_batch(if done.is_ok() { "COMMIT" } else { "ROLLBACK" })?;
        done
    }

    // --- Ajustes, builds e historial ---

    pub fn setting(&self, key: &str) -> Result<Option<String>> {
        self.c.query_row("SELECT value FROM setting WHERE key = ?", [key], |r| r.get(0)).optional()
    }
    pub fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        self.c.execute("INSERT OR REPLACE INTO setting VALUES(?,?)", [key, value]).map(|_| ())
    }

    pub fn save_build(&self, b: &Build) -> Result<i64> {
        let json = serde_json::to_string(b).map_err(|e| rusqlite::Error::ToSqlConversionFailure(e.into()))?;
        match b.id {
            Some(id) => self.c.execute("UPDATE build SET champion = ?, json = ? WHERE id = ?", params![b.champion, json, id]).map(|_| id),
            None => self.c.execute("INSERT INTO build(champion, json) VALUES(?,?)", params![b.champion, json]).map(|_| self.c.last_insert_rowid()),
        }
    }
    pub fn custom_builds(&self, champion: Option<ChampionId>) -> Result<Vec<Build>> {
        let mut q = self.c.prepare_cached("SELECT id, json FROM build WHERE ?1 IS NULL OR champion = ?1 ORDER BY id")?;
        let rows = q.query_map([champion], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
        let mut out = vec![];
        for row in rows {
            let (id, json) = row?;
            // Una build ilegible no debe impedir ver las demás.
            if let Ok(b) = serde_json::from_str::<Build>(&json) {
                out.push(Build { id: Some(id), kind: BuildKind::Custom, ..b });
            }
        }
        Ok(out)
    }
    pub fn delete_build(&self, id: i64) -> Result<()> {
        self.c.execute("DELETE FROM build WHERE id = ?", [id]).map(|_| ())
    }

    /// Repetir la misma partida no duplica ni borra la nota.
    pub fn add_game(&self, g: &PlayedGame) -> Result<()> {
        self.c.execute("INSERT OR IGNORE INTO game VALUES(?,?,?,?,?,?)",
            params![g.id as i64, g.champion, g.role.map(|r| r.index() as i64), g.win, g.note, g.at]).map(|_| ())
    }
    pub fn games(&self) -> Result<Vec<PlayedGame>> {
        let mut q = self.c.prepare("SELECT id, champion, role, win, note, at FROM game ORDER BY at DESC LIMIT 200")?;
        let rows = q.query_map([], |r| Ok(PlayedGame {
            id: r.get::<_, i64>(0)? as u64, champion: r.get(1)?, role: r.get::<_, Option<i64>>(2)?.and_then(role),
            win: r.get(3)?, note: r.get(4)?, at: r.get(5)?,
        }))?;
        rows.collect()
    }
    pub fn set_note(&self, id: u64, note: &str) -> Result<()> {
        self.c.execute("UPDATE game SET note = ? WHERE id = ?", params![note, id as i64]).map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub fn row(id: &str, patch: &str, blue_win: bool, base: u32) -> MatchRow {
        let parts = (0..10).map(|i| Part {
            team: (i / 5) as u8, role: Some(Role::ALL[i % 5]), champion: base + i as u32, spells: [4, 14],
            runes: Runes { primary_style: 8000, sub_style: 8100, perks: vec![1; 9] }, items: vec![3031, 3094], ordered: true,
            boots: Some(3006), starter: vec![1055, 2003], skills: vec![1, 2, 3],
        }).collect();
        MatchRow { id: id.into(), patch: patch.into(), created: 1, blue_win, parts }
    }
    fn patches() -> [String; 2] {
        ["16.24".into(), "16.23".into()]
    }

    #[test]
    fn matches_round_trip_with_patch_weights() {
        let mut db = Db::memory().unwrap();
        db.insert_match(&row("LA1_1", "16.24", true, 1)).unwrap();
        db.insert_match(&row("LA1_1", "16.24", true, 1)).unwrap(); // idempotente
        db.insert_match(&row("LA2_2", "16.23", false, 1)).unwrap();
        db.insert_match(&row("LA2_3", "16.20", false, 1)).unwrap();
        let s = db.stats(&patches()).unwrap();
        assert_eq!(s.matches, 2);
        let r = s.solo((1, Role::Top));
        assert!((r.games - 1.4).abs() < 1e-9 && (r.wins - 1.0).abs() < 1e-9);
        let v = db.samples(6, Role::Top, &patches()).unwrap();
        assert_eq!(v.len(), 2);
        assert_eq!((v[0].enemies.len(), v[0].boots, v[0].starter.clone()), (5, Some(3006), vec![1055, 2003]));
        assert_eq!(v.iter().filter(|s| s.win).count(), 1);
        assert_eq!(db.prune(&patches()).unwrap(), 1);
        assert_eq!(db.match_count(&patches()).unwrap(), 2);
    }

    #[test]
    fn global_list_keeps_the_detail() {
        let mut db = Db::memory().unwrap();
        let g = |champion, games, at| Global { champion, role: Some(Role::Middle), games, wins: games / 2, at, ..Default::default() };
        db.save_global_list(&[g(103, 100, 0), g(4, 50, 0)]).unwrap();
        db.save_global(&Global { versus: vec![(4, 20, 9)], ..g(103, 100, 7) }).unwrap();
        db.save_global_list(&[g(103, 200, 0)]).unwrap();
        let a = db.global(103, Role::Middle).unwrap().unwrap();
        assert_eq!((a.games, a.wins, a.at, a.versus), (200, 100, 7, vec![(4, 20, 9)]));
        // Quien sale de la lista deja de contar.
        assert_eq!(db.global(4, Role::Middle).unwrap().unwrap().games, 0);
        assert_eq!(db.globals().unwrap().len(), 2);
    }

    #[test]
    fn queue_skips_known_matches_and_rotates_players() {
        let mut db = Db::memory().unwrap();
        db.insert_match(&row("LA1_1", "16.24", true, 1)).unwrap();
        db.add_pending(&["LA1_1".into(), "LA1_2".into()]).unwrap();
        assert_eq!(db.next_pending().unwrap().as_deref(), Some("LA1_2"));
        db.finish_pending("LA1_2").unwrap();
        db.add_pending(&["LA1_2".into()]).unwrap();
        assert_eq!(db.next_pending().unwrap(), None);
        db.add_players("LA1", ["a", "b"].into_iter()).unwrap();
        db.add_players("LA2", ["c"].into_iter()).unwrap();
        let only = ["LA1".to_string()];
        assert_eq!(db.next_player(&only, 100, 50).unwrap().as_deref(), Some("a"));
        assert_eq!(db.next_player(&only, 100, 50).unwrap().as_deref(), Some("b"));
        assert_eq!(db.next_player(&only, 100, 50).unwrap(), None);
    }

    #[test]
    fn builds_and_history() {
        let db = Db::memory().unwrap();
        let id = db.save_build(&Build { champion: 103, title: "Mía".into(), ..Default::default() }).unwrap();
        db.save_build(&Build { id: Some(id), champion: 103, title: "Otra".into(), ..Default::default() }).unwrap();
        let b = db.custom_builds(Some(103)).unwrap();
        assert_eq!((b.len(), b[0].title.as_str(), b[0].kind), (1, "Otra", BuildKind::Custom));
        assert!(db.custom_builds(Some(1)).unwrap().is_empty());
        db.delete_build(id).unwrap();
        assert!(db.custom_builds(None).unwrap().is_empty());
        let g = PlayedGame { id: 5, champion: 103, role: Some(Role::Middle), win: true, note: String::new(), at: 9 };
        db.add_game(&g).unwrap();
        db.set_note(5, "bien").unwrap();
        db.add_game(&g).unwrap();
        assert_eq!(db.games().unwrap()[0].note, "bien");
    }
}
