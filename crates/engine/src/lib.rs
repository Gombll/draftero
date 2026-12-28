//! Puntuación del draft. Puro: sin red, disco ni reloj.
//!
//! Se trabaja en log-odds. Cada enfrentamiento o dúo aporta solo lo que se
//! desvía de lo esperado por la fuerza individual, para no contarla dos veces.
mod builds;
mod evaluate;
mod stats;
pub use evaluate::{evaluate, Report};
pub use builds::{builds, Sample};
pub use stats::{Base, Record, Seat, Stats, TeamLine};

use model::*;
use std::collections::{BTreeMap, HashMap, HashSet};

/// Partidas ficticias hacia lo esperado: `K = 4 / σ²`, con σ la variación típica
/// del efecto en log-odds, algo por encima para no pecar de confianza. Con K
/// menores el modelo pierde contra una moneda en partidas no vistas (`evaluate`).
const SOLO_PRIOR: f64 = 900.0;
const LANE_PRIOR: f64 = 600.0;
const PAIR_PRIOR: f64 = 5000.0;
/// Cuánto pesa la referencia mundial frente a las partidas propias: supone que
/// un campeón varía cerca de 1 punto entre regiones (misma fórmula que arriba).
const REGION_PRIOR: f64 = 2500.0;
/// Por debajo, las estadísticas no superan al azar: confianza siempre baja.
pub const MIN_MATCHES: u32 = 5000;
const MAX_COMPOSITION: f64 = 0.16;
const MAX_PERSONAL: f64 = 0.20;

fn logit(p: f64) -> f64 {
    (p / (1.0 - p)).ln()
}
fn sigmoid(x: f64) -> f64 {
    1.0 / (1.0 + (-x).exp())
}
/// Log-odds a puntos porcentuales alrededor del 50 %.
fn points(x: f64) -> f64 {
    (sigmoid(x) - 0.5) * 100.0
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Personal {
    pub mastery_points: u32,
    pub games: u32,
    pub wins: u32,
}

#[derive(Clone, Debug, Default)]
pub struct Profile {
    pub pool: HashSet<ChampionId>,
    pub history: HashMap<ChampionId, Personal>,
}

pub struct Engine<'a> {
    pub stats: &'a Stats,
    pub champions: &'a BTreeMap<ChampionId, Champion>,
    pub profile: &'a Profile,
}

pub struct Options {
    pub limit: usize,
    pub only_pool: bool,
    /// Campeones que el cliente permite elegir; `None` si no se sabe.
    pub available: Option<HashSet<ChampionId>>,
}

impl Default for Options {
    fn default() -> Self {
        Self { limit: 5, only_pool: false, available: None }
    }
}

struct Context {
    role: Role,
    allies: Vec<Seat>,
    enemies: Vec<Seat>,
}

impl Engine<'_> {
    fn name(&self, id: ChampionId) -> &str {
        self.champions.get(&id).map_or("?", |c| c.name.as_str())
    }

    fn strength(&self, seat: Seat) -> f64 {
        let base = self.stats.base.solo(seat);
        let prior = if base.games > 0.0 { REGION_PRIOR } else { SOLO_PRIOR };
        logit(self.stats.solo(seat).shrunk(base.shrunk(0.5, SOLO_PRIOR), prior))
    }

    fn base_strength(&self, seat: Seat) -> f64 {
        logit(self.stats.base.solo(seat).shrunk(0.5, SOLO_PRIOR))
    }

    /// Lo que un par se desvía de lo esperado: primero en la referencia y
    /// luego en las partidas propias, que parten de esa desviación.
    fn deviation(own: Record, expected: f64, base: Record, base_expected: f64, prior: f64) -> f64 {
        let start = if base.games > 0.0 { logit(base.shrunk(sigmoid(base_expected), prior)) - base_expected } else { 0.0 };
        logit(own.shrunk(sigmoid(expected + start), prior)) - expected
    }

    /// Desviación frente a lo esperado contra ese rival.
    fn versus(&self, me: Seat, enemy: Seat) -> f64 {
        let expected = self.strength(me) - self.strength(enemy);
        let prior = if me.1 == enemy.1 { LANE_PRIOR } else { PAIR_PRIOR };
        let base = self.base_strength(me) - self.base_strength(enemy);
        Self::deviation(self.stats.versus(me, enemy), expected, self.stats.base.versus(me, enemy), base, prior)
    }

    fn with(&self, me: Seat, ally: Seat) -> f64 {
        let expected = self.strength(me) + self.strength(ally);
        let base = self.base_strength(me) + self.base_strength(ally);
        Self::deviation(self.stats.with(me, ally), expected, self.stats.base.with(me, ally), base, PAIR_PRIOR)
    }

    fn context(&self, draft: &Draft) -> Option<Context> {
        let role = draft.my_role?;
        let mut picks: Vec<_> = draft.allies.iter().filter(|s| !s.is_me)
            .filter_map(|s| s.champion.map(|c| (c, s.role.filter(|r| *r != role)))).collect();
        // Mi asiento queda reservado con un campeón ficticio.
        picks.push((0, Some(role)));
        let mut allies = self.stats.assign_roles(&picks);
        allies.retain(|(c, _)| *c != 0);
        let enemies: Vec<_> = draft.enemies.iter()
            .filter_map(|s| s.champion.map(|c| (c, s.role))).collect();
        Some(Context { role, allies, enemies: self.stats.assign_roles(&enemies) })
    }

    pub fn suggest_picks(&self, draft: &Draft, opt: &Options) -> Vec<Suggestion> {
        let Some(ctx) = self.context(draft) else { return vec![] };
        let mut taken: HashSet<_> = draft.bans.iter().copied().collect();
        taken.extend(draft.enemies.iter().filter_map(|s| s.champion));
        taken.extend(draft.allies.iter().filter(|s| !s.is_me).filter_map(|s| s.champion));

        let mut ids: HashSet<ChampionId> = self.profile.pool.clone();
        if !opt.only_pool {
            let floor = (self.stats.matches as f64 * 0.005).clamp(3.0, 40.0);
            ids.extend(self.stats.champions_in(ctx.role).filter(|(_, games)| *games >= floor).map(|(c, _)| c));
        }
        let mut out: Vec<_> = ids.into_iter()
            .filter(|c| self.champions.contains_key(c) && !taken.contains(c))
            .filter(|c| opt.available.as_ref().is_none_or(|a| a.contains(c)))
            .map(|c| self.score(c, &ctx))
            .collect();
        sort(&mut out);
        out.truncate(opt.limit);
        out
    }

    /// Valora un campeón concreto, por ejemplo el que tienes marcado.
    pub fn evaluate(&self, draft: &Draft, champion: ChampionId) -> Option<Suggestion> {
        self.context(draft).map(|ctx| self.score(champion, &ctx))
    }

    fn score(&self, champion: ChampionId, ctx: &Context) -> Suggestion {
        let me = (champion, ctx.role);
        let games = self.stats.games(me);
        let mut reasons = vec![];
        let mut total = self.strength(me);
        if games >= 1.0 {
            reasons.push(Reason {
                kind: ReasonKind::Patch,
                text: match points(total) {
                    p if p >= 0.7 => "Rinde bien en el parche actual".into(),
                    p if p <= -0.7 => "Rinde por debajo de la media en el parche".into(),
                    _ => "Rendimiento medio en el parche".into(),
                },
                points: points(total),
            });
        }

        for enemy in &ctx.enemies {
            let d = self.versus(me, *enemy);
            total += d;
            if points(d).abs() >= 0.5 {
                let lane = if enemy.1 == ctx.role { " en línea" } else { "" };
                let verb = if d > 0.0 { "Le va bien contra" } else { "Sufre contra" };
                reasons.push(Reason {
                    kind: ReasonKind::Matchup,
                    text: format!("{verb} {}{lane}", self.name(enemy.0)),
                    points: points(d),
                });
            }
        }
        for ally in &ctx.allies {
            let d = self.with(me, *ally);
            total += d;
            if points(d).abs() >= 0.5 {
                let verb = if d > 0.0 { "Combina bien con" } else { "Combina mal con" };
                reasons.push(Reason {
                    kind: ReasonKind::Synergy,
                    text: format!("{verb} {}", self.name(ally.0)),
                    points: points(d),
                });
            }
        }

        let comp = self.composition(champion, ctx, &mut reasons);
        total += comp;

        // Solo importa mientras no se vea a mi rival directo.
        if !ctx.enemies.iter().any(|e| e.1 == ctx.role) {
            let risk = self.counter_risk(me);
            total -= risk;
            if points(risk) >= 0.4 {
                reasons.push(Reason {
                    kind: ReasonKind::Risk,
                    text: "Aún pueden responder con un counter".into(),
                    points: -points(risk),
                });
            }
        }

        let personal = self.personal(champion);
        total += personal;
        if points(personal).abs() >= 0.4 {
            reasons.push(Reason {
                kind: ReasonKind::Personal,
                text: if personal > 0.0 { "Tienes experiencia con este campeón" }
                      else { "Tus resultados recientes con él son flojos" }.into(),
                points: points(personal),
            });
        }

        reasons.sort_by(|a, b| b.points.abs().total_cmp(&a.points.abs()));
        Suggestion {
            champion,
            score: sigmoid(total) * 100.0,
            games: games.round() as u32,
            confidence: self.confidence(me, ctx),
            in_pool: self.profile.pool.contains(&champion),
            reasons,
        }
    }

    /// Heurística, no estadística: por eso su peso está acotado.
    fn composition(&self, champion: ChampionId, ctx: &Context, reasons: &mut Vec<Reason>) -> f64 {
        let Some(me) = self.champions.get(&champion) else { return 0.0 };
        let team: Vec<_> = ctx.allies.iter().filter_map(|(c, _)| self.champions.get(c)).collect();
        if team.len() < 2 {
            return 0.0;
        }
        let mut sum = 0.0;
        let mut push = |v: f64, text: &str| {
            sum += v;
            reasons.push(Reason { kind: ReasonKind::Composition, text: text.into(), points: points(v) });
        };
        let count = |d: Damage| team.iter().filter(|c| c.damage == d).count();
        let (ad, ap) = (count(Damage::Physical), count(Damage::Magic));
        if ad >= 3 && ap == 0 {
            match me.damage {
                Damage::Magic => push(0.08, "Aporta daño mágico a un equipo de daño físico"),
                Damage::Physical => push(-0.06, "El equipo quedaría casi todo de daño físico"),
                Damage::Mixed => {}
            }
        } else if ap >= 3 && ad == 0 {
            match me.damage {
                Damage::Physical => push(0.08, "Aporta daño físico a un equipo de daño mágico"),
                Damage::Magic => push(-0.06, "El equipo quedaría casi todo de daño mágico"),
                Damage::Mixed => {}
            }
        }
        if team.len() >= 3 && team.iter().all(|c| c.durability < 2) && me.durability >= 2 {
            push(0.06, "Da la primera línea que falta");
        }
        if team.len() >= 3 && team.iter().map(|c| c.crowd_control as u32).sum::<u32>() <= 3 && me.crowd_control >= 2 {
            push(0.04, "Suma el control que falta");
        }
        sum.clamp(-MAX_COMPOSITION, MAX_COMPOSITION)
    }

    /// Media de enfrentamientos desfavorables, ponderada por popularidad.
    fn counter_risk(&self, me: Seat) -> f64 {
        let (mut sum, mut weight) = (0.0, 0.0);
        for (enemy, games) in self.stats.champions_in(me.1) {
            if enemy != me.0 {
                sum += games * (-self.versus(me, (enemy, me.1))).max(0.0);
                weight += games;
            }
        }
        if weight > 0.0 { sum / weight } else { 0.0 }
    }

    fn personal(&self, champion: ChampionId) -> f64 {
        let h = self.profile.history.get(&champion).copied().unwrap_or_default();
        // Maestría con rendimientos decrecientes: ~0,10 a partir de 100 mil puntos.
        let mastery = 0.10 * (h.mastery_points as f64 / 100_000.0).min(1.0).sqrt();
        let pool = if self.profile.pool.contains(&champion) { 0.04 } else { 0.0 };
        let mine = Record { games: h.games as f64, wins: h.wins as f64 };
        (mastery + pool + logit(mine.shrunk(0.5, 30.0))).clamp(-MAX_PERSONAL, MAX_PERSONAL)
    }

    fn confidence(&self, me: Seat, ctx: &Context) -> Confidence {
        let solo = self.stats.games(me);
        let lane = ctx.enemies.iter().find(|e| e.1 == ctx.role).map(|e| self.stats.versus_games(me, *e));
        match solo {
            g if g < 1.0 => Confidence::None,
            _ if !self.trusted(me) => Confidence::Low,
            g if g < 100.0 => Confidence::Low,
            g if g >= 500.0 && lane.is_none_or(|l| l >= 60.0) => Confidence::High,
            _ => Confidence::Medium,
        }
    }

    /// Con pocas partidas propias solo vale lo que respalde la referencia.
    fn trusted(&self, seat: Seat) -> bool {
        self.stats.matches >= MIN_MATCHES || self.stats.base.solo(seat).games > 0.0
    }

    pub fn suggest_bans(&self, draft: &Draft, limit: usize) -> Vec<Suggestion> {
        let Some(role) = draft.my_role else { return vec![] };
        let mut skip: HashSet<_> = draft.bans.iter().copied().collect();
        // No proponer lo que un aliado quiere jugar ni mis propios campeones.
        skip.extend(draft.allies.iter().filter_map(|s| s.champion));
        skip.extend(&self.profile.pool);

        let mut out = vec![];
        for (enemy, games) in self.stats.champions_in(role) {
            if skip.contains(&enemy) || !self.champions.contains_key(&enemy) || games < 3.0 {
                continue;
            }
            let seat = (enemy, role);
            let strength = self.strength(seat);
            let presence = self.stats.presence(seat).min(1.0);
            let hurt: Vec<_> = self.profile.pool.iter()
                .filter(|c| self.stats.games((**c, role)) >= 1.0)
                .map(|c| (*c, -self.versus((*c, role), seat))).collect();
            let vs_pool = if hurt.is_empty() { 0.0 } else { hurt.iter().map(|h| h.1).sum::<f64>() / hurt.len() as f64 };
            // Lo que ahorra un ban: cuánto daña por lo probable que es cruzárselo.
            let threat = (strength + vs_pool) * presence;
            let mut reasons = vec![Reason {
                kind: ReasonKind::Patch,
                text: format!("Aparece en el {:.0} % de las partidas en tu rol", presence * 100.0),
                points: points(strength),
            }];
            if let Some((c, d)) = hurt.iter().max_by(|a, b| a.1.total_cmp(&b.1)).filter(|h| points(h.1) >= 0.5) {
                reasons.push(Reason {
                    kind: ReasonKind::Matchup,
                    text: format!("Complica a tu {}", self.name(*c)),
                    points: points(*d),
                });
            }
            out.push(Suggestion {
                champion: enemy,
                score: sigmoid(threat) * 100.0,
                games: games.round() as u32,
                confidence: if games < 100.0 || !self.trusted(seat) { Confidence::Low } else if games < 500.0 { Confidence::Medium } else { Confidence::High },
                in_pool: false,
                reasons,
            });
        }
        sort(&mut out);
        out.truncate(limit);
        out
    }

    /// Mejores y peores rivales de línea: `(buenos, malos)`.
    pub fn matchups(&self, me: Seat, limit: usize) -> (Vec<Matchup>, Vec<Matchup>) {
        let mut all: Vec<Matchup> = self.stats.champions_in(me.1).filter(|(c, _)| *c != me.0).filter_map(|(c, _)| {
            let games = self.stats.versus_games(me, (c, me.1));
            (games >= 5.0).then(|| Matchup { champion: c, points: points(self.versus(me, (c, me.1))), games: games.round() as u32 })
        }).collect();
        all.sort_by(|a, b| b.points.total_cmp(&a.points).then(a.champion.cmp(&b.champion)));
        let bad = all.iter().rev().filter(|m| m.points < 0.0).take(limit).cloned().collect();
        all.retain(|m| m.points > 0.0);
        all.truncate(limit);
        (all, bad)
    }

    /// Porcentaje de victorias corregido por muestra.
    pub fn win_rate(&self, seat: Seat) -> f64 {
        sigmoid(self.strength(seat)) * 100.0
    }

    /// Probabilidad estimada para el equipo `a`; se usa para validar el modelo.
    pub fn predict(&self, a: &[Seat], b: &[Seat]) -> f64 {
        let mut x = 0.0;
        for (i, me) in a.iter().enumerate() {
            x += self.strength(*me);
            x += b.iter().map(|e| self.versus(*me, *e)).sum::<f64>();
            x += a[i + 1..].iter().map(|o| self.with(*me, *o)).sum::<f64>();
        }
        for (i, e) in b.iter().enumerate() {
            x -= self.strength(*e);
            x -= b[i + 1..].iter().map(|o| self.with(*e, *o)).sum::<f64>();
        }
        sigmoid(x)
    }
}

fn sort(v: &mut [Suggestion]) {
    // Desempate por id para que la lista no baile entre recálculos.
    v.sort_by(|a, b| b.score.total_cmp(&a.score).then(a.champion.cmp(&b.champion)));
}

#[cfg(test)]
mod tests;
