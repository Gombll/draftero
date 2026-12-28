//! Resume muchas partidas de un campeón en 1 a 3 builds.
use crate::{Record, Seat};
use model::*;
use std::collections::{BTreeMap, HashMap};
use std::hash::Hash;

#[derive(Clone, Debug, Default)]
pub struct Sample {
    pub win: bool,
    pub weight: f64,
    pub runes: Runes,
    pub spells: [u32; 2],
    pub starter: Vec<u32>,
    /// Objetos completados en orden de compra, o los finales si no hay línea de tiempo.
    pub items: Vec<u32>,
    pub ordered: bool,
    pub boots: Option<u32>,
    pub skills: Vec<u8>,
    pub enemies: Vec<Seat>,
}

/// Mínimo para separar una variante; por debajo sería ruido.
const MIN_VARIANT: usize = 12;

pub fn builds(champion: ChampionId, role: Role, samples: &[Sample], enemies: &[Seat], champions: &BTreeMap<ChampionId, Champion>) -> Vec<Build> {
    let samples: Vec<&Sample> = samples.iter().filter(|s| s.runes.is_complete()).collect();
    let groups = group(&samples);
    let Some(standard) = groups.first().and_then(|g| summarize(g)) else { return vec![] };
    let mut out = vec![Build { kind: BuildKind::Standard, title: "Estándar".into(), ..standard }];

    if enemies.len() >= 3 {
        let now = shape(enemies, champions);
        let near: Vec<&Sample> = samples.iter().copied().filter(|s| {
            let then = shape(&s.enemies, champions);
            now.0.abs_diff(then.0) <= 1 && now.1.abs_diff(then.1) <= 1
        }).collect();
        if near.len() >= MIN_VARIANT {
            if let Some(b) = group(&near).first().and_then(|g| summarize(g)).filter(|b| differs(b, &out)) {
                let title = match now {
                    (_, tanks) if tanks >= 3 => "Contra tanques",
                    (magic, _) if magic >= 4 => "Contra daño mágico",
                    (magic, _) if magic <= 1 => "Contra daño físico",
                    _ => "Contra esta composición",
                };
                out.push(Build { kind: BuildKind::VersusComp, title: title.into(), ..b });
            }
        }
    }
    if let Some(b) = groups.get(1).filter(|g| g.len() >= MIN_VARIANT).and_then(|g| summarize(g)).filter(|b| differs(b, &out)) {
        out.push(Build { kind: BuildKind::Alternative, title: "Alternativa".into(), ..b });
    }
    for b in &mut out {
        b.champion = champion;
        b.role = Some(role);
    }
    out
}

/// (rivales de daño mágico, rivales muy resistentes)
fn shape(enemies: &[Seat], champions: &BTreeMap<ChampionId, Champion>) -> (usize, usize) {
    let known: Vec<_> = enemies.iter().filter_map(|(c, _)| champions.get(c)).collect();
    // Con menos de cinco visibles se escala para poder comparar.
    let scale = |n: usize| if known.is_empty() { 0 } else { (n * 5 + known.len() / 2) / known.len() };
    (scale(known.iter().filter(|c| c.damage == Damage::Magic).count()), scale(known.iter().filter(|c| c.durability >= 3).count()))
}

fn differs(b: &Build, others: &[Build]) -> bool {
    others.iter().all(|o| o.runes != b.runes || o.core != b.core || o.spells != b.spells)
}

/// Agrupa por runa clave y ordena por popularidad corregida con resultados.
fn group<'a>(samples: &[&'a Sample]) -> Vec<Vec<&'a Sample>> {
    let mut map: BTreeMap<u32, Vec<&Sample>> = BTreeMap::new();
    for s in samples {
        map.entry(s.runes.perks[0]).or_default().push(s);
    }
    let value = |g: &Vec<&Sample>| {
        let mut r = Record::default();
        g.iter().for_each(|s| r.add(s.win, s.weight));
        r.games.sqrt() * (r.shrunk(0.5, 60.0) - 0.40).max(0.01)
    };
    let mut out: Vec<_> = map.into_values().collect();
    out.sort_by(|a, b| value(b).total_cmp(&value(a)));
    out
}

fn mode<T: Eq + Hash + Ord + Clone>(values: impl Iterator<Item = (T, f64)>) -> Option<T> {
    let mut m: HashMap<T, f64> = HashMap::new();
    for (v, w) in values {
        *m.entry(v).or_default() += w;
    }
    m.into_iter().max_by(|a, b| a.1.total_cmp(&b.1).then_with(|| b.0.cmp(&a.0))).map(|x| x.0)
}

fn summarize(g: &[&Sample]) -> Option<Build> {
    let page = mode(g.iter().map(|s| ((s.runes.primary_style, s.runes.sub_style, s.runes.perks.clone()), s.weight)))?;
    let sorted = |s: &Sample| { let mut x = s.spells; x.sort_unstable(); x };
    let mut core: Vec<u32> = vec![];
    // Con orden de compra real se elige cada puesto condicionado al anterior.
    let ordered: Vec<_> = g.iter().filter(|s| s.ordered).collect();
    if ordered.len() >= 5 {
        for i in 0..3 {
            let next = mode(ordered.iter().filter(|s| s.items.len() > i && s.items[..i] == core[..]).map(|s| (s.items[i], s.weight)))
                .or_else(|| mode(ordered.iter().filter_map(|s| s.items.get(i).filter(|x| !core.contains(x)).map(|x| (*x, s.weight)))));
            core.extend(next);
        }
    }
    let mut common: BTreeMap<u32, f64> = BTreeMap::new();
    for s in g {
        for i in &s.items {
            *common.entry(*i).or_default() += s.weight;
        }
    }
    let mut common: Vec<_> = common.into_iter().collect();
    common.sort_by(|a, b| b.1.total_cmp(&a.1));
    let mut rest = common.into_iter().map(|c| c.0).filter(|i| !core.contains(i)).collect::<Vec<_>>().into_iter();
    let missing = 3usize.saturating_sub(core.len());
    let fill: Vec<_> = rest.by_ref().take(missing).collect();
    core.extend(fill);

    Some(Build {
        runes: Runes { primary_style: page.0, sub_style: page.1, perks: page.2 },
        spells: mode(g.iter().map(|s| (sorted(s), s.weight)))?,
        starter: mode(g.iter().filter(|s| !s.starter.is_empty()).map(|s| (s.starter.clone(), s.weight))).unwrap_or_default(),
        boots: mode(g.iter().filter_map(|s| s.boots.map(|b| (b, s.weight)))),
        core,
        situational: rest.take(6).collect(),
        skills: skills(g),
        games: g.len() as u32,
        wins: g.iter().filter(|s| s.win).count() as u32,
        ..Default::default()
    })
}

/// Habilidad más subida en cada nivel, sin pasar de cinco puntos en Q, W o E.
fn skills(g: &[&Sample]) -> Vec<u8> {
    let mut out: Vec<u8> = vec![];
    for level in 0..18 {
        let full = |k: u8| k < 4 && out.iter().filter(|x| **x == k).count() >= 5;
        match mode(g.iter().filter_map(|s| s.skills.get(level).filter(|k| !full(**k)).map(|k| (*k, s.weight)))) {
            Some(k) => out.push(k),
            None => break,
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(keystone: u32, items: &[u32], win: bool, enemies: &[u32]) -> Sample {
        Sample {
            win, weight: 1.0, spells: [14, 4], starter: vec![1056], boots: Some(3020), ordered: true, items: items.to_vec(),
            runes: Runes { primary_style: 8100, sub_style: 8200, perks: vec![keystone, 1, 2, 3, 4, 5, 6, 7, 8] },
            skills: vec![1, 2, 3, 1, 1, 4, 1, 1, 1, 1], enemies: enemies.iter().map(|e| (*e, Role::Top)).collect(),
        }
    }
    fn champs() -> BTreeMap<u32, Champion> {
        let c = |id, damage, durability| (id, Champion { id, damage, durability, ..Default::default() });
        [c(1, Damage::Magic, 1), c(2, Damage::Physical, 1), c(3, Damage::Physical, 3)].into()
    }

    #[test]
    fn three_builds_when_data_supports_them() {
        let mut v = vec![];
        for i in 0..60 { v.push(sample(10, &[100, 101, 102], i % 2 == 0, &[1, 1, 1, 2, 2])); }
        for i in 0..20 { v.push(sample(10, &[200, 101, 102], i % 2 == 0, &[3, 3, 3, 3, 2])); }
        for i in 0..20 { v.push(sample(20, &[300, 301, 302], i % 2 == 0, &[1, 1, 1, 2, 2])); }
        let b = builds(103, Role::Middle, &v, &[(3, Role::Top), (3, Role::Jungle), (3, Role::Utility), (2, Role::Bottom)], &champs());
        assert_eq!(b.iter().map(|x| x.kind).collect::<Vec<_>>(), vec![BuildKind::Standard, BuildKind::VersusComp, BuildKind::Alternative]);
        assert_eq!(b[0].core, vec![100, 101, 102]);
        assert_eq!((b[1].core[0], b[1].title.as_str()), (200, "Contra tanques"));
        assert_eq!(b[2].runes.perks[0], 20);
        assert_eq!(b[0].spells, [4, 14]);
        assert!(b[0].skills.iter().filter(|s| **s == 1).count() <= 5);
    }

    #[test]
    fn no_data_or_broken_runes_give_no_build() {
        assert!(builds(1, Role::Top, &[], &[], &champs()).is_empty());
        let mut s = sample(10, &[1], true, &[]);
        s.runes.perks.pop();
        assert!(builds(1, Role::Top, &[s], &[], &champs()).is_empty());
    }

    #[test]
    fn unordered_games_still_fill_the_core() {
        let mut s = sample(10, &[5, 6, 7, 8], true, &[]);
        s.ordered = false;
        let b = builds(1, Role::Top, &[s], &[], &champs());
        assert_eq!((b[0].core.len(), b[0].situational.len()), (3, 1));
    }
}
