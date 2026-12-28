use model::{ChampionId, Global, Role};
use std::collections::HashMap;

/// Partidas y victorias ponderadas por antigüedad del parche.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Record {
    pub games: f64,
    pub wins: f64,
}

impl Record {
    pub fn add(&mut self, win: bool, weight: f64) {
        self.games += weight;
        if win {
            self.wins += weight;
        }
    }

    /// Tasa corregida hacia `prior` como si hubiera `strength` partidas previas.
    pub fn shrunk(&self, prior: f64, strength: f64) -> f64 {
        (self.wins + prior * strength) / (self.games + strength)
    }
}

pub type Seat = (ChampionId, Role);

#[derive(Clone, Debug, Default)]
pub struct Stats {
    solo: HashMap<Seat, Record>,
    /// Clave: (yo, rival). Se guarda en ambos sentidos.
    versus: HashMap<(Seat, Seat), Record>,
    /// Clave: (yo, aliado). Se guarda en ambos sentidos.
    with: HashMap<(Seat, Seat), Record>,
    role_games: [f64; 5],
    pub matches: u32,
    /// Referencia mundial: orienta, y las partidas propias la corrigen.
    pub base: Base,
}

/// Agregados de OP.GG. Van aparte de las partidas propias porque su volumen,
/// cientos de miles, taparía lo que pasa en LAN y LAS si se sumaran.
#[derive(Clone, Debug, Default)]
pub struct Base {
    solo: HashMap<Seat, Record>,
    versus: HashMap<(Seat, Seat), Record>,
    with: HashMap<(Seat, Seat), Record>,
    role_games: [f64; 5],
}

impl Base {
    pub fn new(list: &[Global]) -> Base {
        let mut b = Base::default();
        let rec = |games: u32, wins: u32| Record { games: games as f64, wins: wins.min(games) as f64 };
        for g in list {
            let Some(role) = g.role else { continue };
            let me = (g.champion, role);
            if g.games > 0 {
                b.solo.insert(me, rec(g.games, g.wins));
                b.role_games[role.index()] += g.games as f64;
            }
            for (enemy, games, wins) in &g.versus {
                let (enemy, r) = ((*enemy, role), rec(*games, *wins));
                b.versus.insert((me, enemy), r);
                b.versus.insert((enemy, me), Record { games: r.games, wins: r.games - r.wins });
            }
            for (ally, ally_role, games, wins) in &g.with {
                let (ally, r) = ((*ally, *ally_role), rec(*games, *wins));
                b.with.insert((me, ally), r);
                b.with.insert((ally, me), r);
            }
        }
        b
    }

    pub fn solo(&self, seat: Seat) -> Record {
        self.solo.get(&seat).copied().unwrap_or_default()
    }
    /// Vacío si falta la fuerza individual de alguno: no habría con qué comparar.
    fn pair(&self, map: &HashMap<(Seat, Seat), Record>, a: Seat, b: Seat) -> Record {
        if self.solo.contains_key(&a) && self.solo.contains_key(&b) { map.get(&(a, b)).copied().unwrap_or_default() } else { Record::default() }
    }
    pub fn versus(&self, me: Seat, enemy: Seat) -> Record {
        self.pair(&self.versus, me, enemy)
    }
    pub fn with(&self, me: Seat, ally: Seat) -> Record {
        self.pair(&self.with, me, ally)
    }
}

pub struct TeamLine {
    pub seats: Vec<Seat>,
    pub win: bool,
}

impl Stats {
    pub fn add_match(&mut self, teams: &[TeamLine; 2], weight: f64) {
        self.matches += 1;
        for (team, rival) in [(&teams[0], &teams[1]), (&teams[1], &teams[0])] {
            for (i, seat) in team.seats.iter().enumerate() {
                self.solo.entry(*seat).or_default().add(team.win, weight);
                self.role_games[seat.1.index()] += weight;
                for other in &rival.seats {
                    self.versus.entry((*seat, *other)).or_default().add(team.win, weight);
                }
                for (j, ally) in team.seats.iter().enumerate() {
                    if i != j {
                        self.with.entry((*seat, *ally)).or_default().add(team.win, weight);
                    }
                }
            }
        }
    }

    pub fn solo(&self, seat: Seat) -> Record {
        self.solo.get(&seat).copied().unwrap_or_default()
    }
    pub fn versus(&self, me: Seat, enemy: Seat) -> Record {
        self.versus.get(&(me, enemy)).copied().unwrap_or_default()
    }
    pub fn with(&self, me: Seat, ally: Seat) -> Record {
        self.with.get(&(me, ally)).copied().unwrap_or_default()
    }

    /// Partidas que respaldan un dato, sumando ambas fuentes.
    pub fn games(&self, seat: Seat) -> f64 {
        self.solo(seat).games + self.base.solo(seat).games
    }
    pub fn versus_games(&self, me: Seat, enemy: Seat) -> f64 {
        self.versus(me, enemy).games + self.base.versus(me, enemy).games
    }

    /// Fracción de partidas en las que el campeón aparece en ese rol.
    pub fn presence(&self, seat: Seat) -> f64 {
        // Hay dos jugadores por rol y partida.
        let total = (self.role_games[seat.1.index()] + self.base.role_games[seat.1.index()]) / 2.0;
        if total <= 0.0 { 0.0 } else { self.games(seat) / total }
    }

    /// Campeones vistos en el rol y sus partidas entre ambas fuentes.
    pub fn champions_in(&self, role: Role) -> impl Iterator<Item = (ChampionId, f64)> + '_ {
        let only_base = self.base.solo.keys().filter(|s| !self.solo.contains_key(s));
        self.solo.keys().chain(only_base).filter(move |s| s.1 == role).map(|s| (s.0, self.games(*s)))
    }

    /// Reparte roles entre campeones de rol desconocido maximizando lo habitual.
    pub fn assign_roles(&self, picks: &[(ChampionId, Option<Role>)]) -> Vec<Seat> {
        fn go(
            s: &Stats, picks: &[(ChampionId, Option<Role>)], i: usize, used: &mut [bool; 5],
            now: &mut Vec<Seat>, score: f64, best: &mut (f64, Vec<Seat>),
        ) {
            if i == picks.len() {
                if score > best.0 {
                    *best = (score, now.clone());
                }
                return;
            }
            let (champ, fixed) = picks[i];
            for role in Role::ALL {
                if used[role.index()] || fixed.is_some_and(|f| f != role) {
                    continue;
                }
                used[role.index()] = true;
                now.push((champ, role));
                let p = (s.games((champ, role)) + 0.05).ln();
                go(s, picks, i + 1, used, now, score + p, best);
                now.pop();
                used[role.index()] = false;
            }
        }
        // Dos jugadores con el mismo rol asignado dejarían el reparto sin solución.
        let mut seen = [false; 5];
        let mut clean = vec![];
        for (c, r) in picks.iter().rev().take(5) {
            let r = r.filter(|r| !std::mem::replace(&mut seen[r.index()], true));
            clean.push((*c, r));
        }
        clean.reverse();
        let picks = &clean[..];
        let mut best = (f64::NEG_INFINITY, vec![]);
        go(self, picks, 0, &mut [false; 5], &mut vec![], 0.0, &mut best);
        best.1
    }
}
