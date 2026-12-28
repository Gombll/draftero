use super::*;

fn champ(id: u32, damage: Damage, durability: u8, cc: u8) -> Champion {
    Champion { id, key: format!("C{id}"), name: format!("C{id}"), damage, durability, crowd_control: cc }
}
fn catalog(n: u32) -> BTreeMap<u32, Champion> {
    (1..=n).map(|i| (i, champ(i, Damage::Physical, 1, 1))).collect()
}
fn slot(id: Option<u32>, role: Option<Role>, me: bool) -> Slot {
    Slot { cell_id: 0, champion: id, role, locked: id.is_some(), is_me: me }
}
fn draft(allies: Vec<Slot>, enemies: Vec<Slot>) -> Draft {
    let mut a = vec![slot(None, Some(Role::Middle), true)];
    a.extend(allies);
    Draft { phase: Phase::Pick, allies: a, enemies, my_role: Some(Role::Middle), supported: true, ..Default::default() }
}
fn duel(s: &mut Stats, a: u32, b: u32, a_wins: u32, games: u32) {
    for i in 0..games {
        let w = i < a_wins;
        s.add_match(&[
            TeamLine { seats: vec![(a, Role::Middle)], win: w },
            TeamLine { seats: vec![(b, Role::Middle)], win: !w },
        ], 1.0);
    }
}

#[test]
fn small_samples_do_not_beat_solid_ones() {
    let mut s = Stats::default();
    duel(&mut s, 1, 9, 3, 3); // 100 % en 3 partidas
    duel(&mut s, 2, 8, 550, 1000); // 55 % en 1000
    let (c, p) = (catalog(9), Profile::default());
    let e = Engine { stats: &s, champions: &c, profile: &p };
    assert!(e.strength((2, Role::Middle)) > e.strength((1, Role::Middle)));
}

#[test]
fn counter_is_preferred_and_explained() {
    let mut s = Stats::default();
    duel(&mut s, 1, 3, 260, 400);
    duel(&mut s, 2, 3, 140, 400);
    duel(&mut s, 1, 4, 140, 400);
    duel(&mut s, 2, 4, 260, 400);
    let (c, p) = (catalog(4), Profile::default());
    let e = Engine { stats: &s, champions: &c, profile: &p };
    let r = e.suggest_picks(&draft(vec![], vec![slot(Some(3), None, false)]), &Options::default());
    assert_eq!(r[0].champion, 1);
    assert!(r[0].reasons.iter().any(|x| x.kind == ReasonKind::Matchup && x.points > 0.0 && x.text.contains("C3")));
    assert!(r.iter().all(|x| x.champion != 3), "no sugiere un campeón ya elegido");
}

#[test]
fn respects_bans_availability_and_limit() {
    let mut s = Stats::default();
    for i in (1..20).step_by(2) { duel(&mut s, i, i + 1, 50, 100); }
    let (c, p) = (catalog(20), Profile::default());
    let e = Engine { stats: &s, champions: &c, profile: &p };
    let mut d = draft(vec![], vec![]);
    d.bans = vec![1, 2];
    let opt = Options { available: Some((1..=10).collect()), ..Default::default() };
    let r = e.suggest_picks(&d, &opt);
    assert_eq!(r.len(), 5);
    assert!(r.iter().all(|x| x.champion > 2 && x.champion <= 10));
}

#[test]
fn works_without_data_using_only_the_pool() {
    let s = Stats::default();
    let c = catalog(5);
    let p = Profile { pool: [2, 3].into(), ..Default::default() };
    let e = Engine { stats: &s, champions: &c, profile: &p };
    let r = e.suggest_picks(&draft(vec![], vec![slot(Some(5), None, false)]), &Options::default());
    assert_eq!(r.len(), 2);
    assert!(r.iter().all(|x| x.confidence == Confidence::None && x.score.is_finite()));
}

#[test]
fn magic_damage_balances_a_physical_team() {
    let s = Stats::default();
    let mut c = catalog(6);
    c.insert(6, champ(6, Damage::Magic, 1, 1));
    let p = Profile { pool: [5, 6].into(), ..Default::default() };
    let e = Engine { stats: &s, champions: &c, profile: &p };
    let allies = (1..=3).map(|i| slot(Some(i), None, false)).collect();
    assert_eq!(e.suggest_picks(&draft(allies, vec![]), &Options::default())[0].champion, 6);
}

#[test]
fn bans_skip_allied_intent_and_pool() {
    let mut s = Stats::default();
    duel(&mut s, 1, 2, 60, 100);
    duel(&mut s, 3, 4, 60, 100);
    let c = catalog(4);
    let p = Profile { pool: [4].into(), ..Default::default() };
    let e = Engine { stats: &s, champions: &c, profile: &p };
    let r = e.suggest_bans(&draft(vec![slot(Some(1), Some(Role::Top), false)], vec![]), 5);
    let ids: Vec<_> = r.iter().map(|x| x.champion).collect();
    assert_eq!(ids, vec![3, 2]);
}

#[test]
fn roles_are_unique_and_follow_habit() {
    let mut s = Stats::default();
    for _ in 0..50 {
        s.add_match(&[
            TeamLine { seats: vec![(1, Role::Top), (2, Role::Jungle)], win: true },
            TeamLine { seats: vec![(3, Role::Top), (4, Role::Jungle)], win: false },
        ], 1.0);
    }
    assert_eq!(s.assign_roles(&[(2, None), (1, None)]), vec![(2, Role::Jungle), (1, Role::Top)]);
}

#[test]
fn prediction_is_symmetric() {
    let mut s = Stats::default();
    duel(&mut s, 1, 2, 60, 100);
    let (c, p) = (catalog(2), Profile::default());
    let e = Engine { stats: &s, champions: &c, profile: &p };
    let (a, b) = ([(1, Role::Middle)], [(2, Role::Middle)]);
    assert!((e.predict(&a, &b) + e.predict(&b, &a) - 1.0).abs() < 1e-9);
    assert!(e.predict(&a, &b) > 0.5);
}

#[test]
fn full_draft_is_well_under_100_ms() {
    let mut s = Stats::default();
    // 4000 partidas pseudoaleatorias con 170 campeones.
    let mut x = 12345u64;
    let mut rnd = |n: u64| { x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (x >> 33) % n };
    for _ in 0..4000 {
        let mut ids: Vec<u32> = vec![];
        while ids.len() < 10 {
            let c = rnd(170) as u32 + 1;
            if !ids.contains(&c) { ids.push(c); }
        }
        let line = |v: &[u32]| v.iter().copied().zip(Role::ALL).collect::<Vec<_>>();
        let w = rnd(2) == 0;
        s.add_match(&[TeamLine { seats: line(&ids[..5]), win: w }, TeamLine { seats: line(&ids[5..]), win: !w }], 1.0);
    }
    let (c, p) = (catalog(170), Profile::default());
    let e = Engine { stats: &s, champions: &c, profile: &p };
    let d = draft((1..5).map(|i| slot(Some(i), None, false)).collect(), (5..10).map(|i| slot(Some(i), None, false)).collect());
    let t = std::time::Instant::now();
    let r = e.suggest_picks(&d, &Options::default());
    let ms = t.elapsed().as_secs_f64() * 1000.0;
    println!("sugerencias en {ms:.2} ms (sin optimizar)");
    assert_eq!(r.len(), 5);
    assert!(ms < 100.0, "{ms} ms");
}

fn world(champion: u32, games: u32, wins: u32, versus: Vec<(u32, u32, u32)>) -> Global {
    Global { champion, role: Some(Role::Middle), games, wins, versus, ..Default::default() }
}

#[test]
fn world_reference_works_from_day_one() {
    // 1 le gana a 3; 2 es igual de fuerte pero sin ventaja conocida.
    let base = Base::new(&[world(1, 200_000, 100_000, vec![(3, 5000, 2750)]), world(2, 200_000, 100_000, vec![]), world(3, 200_000, 100_000, vec![])]);
    let mut s = Stats::default();
    s.base = base;
    let (c, p) = (catalog(3), Profile::default());
    let e = Engine { stats: &s, champions: &c, profile: &p };
    let r = e.suggest_picks(&draft(vec![], vec![slot(Some(3), Some(Role::Middle), false)]), &Options::default());
    assert_eq!((r[0].champion, r[0].confidence, r[1].confidence), (1, Confidence::High, Confidence::Medium));
    assert!(e.versus((1, Role::Middle), (3, Role::Middle)) > 0.0);
    let there = e.versus((1, Role::Middle), (3, Role::Middle));
    let back = e.versus((3, Role::Middle), (1, Role::Middle));
    assert!((there + back).abs() < 1e-9, "vale en ambos sentidos");
    assert_eq!(e.matchups((1, Role::Middle), 5).0[0].champion, 3);
    assert!(!e.suggest_bans(&draft(vec![], vec![]), 5).is_empty());
}

#[test]
fn own_matches_correct_the_world_reference() {
    let base = || Base::new(&[world(1, 300_000, 156_000, vec![]), world(2, 300_000, 150_000, vec![])]);
    let (c, p) = (catalog(9), Profile::default());
    let rate = |own: u32| {
        let mut s = Stats::default();
        s.base = base();
        duel(&mut s, 1, 9, own * 45 / 100, own); // en tu región solo gana el 45 %
        Engine { stats: &s, champions: &c, profile: &p }.win_rate((1, Role::Middle))
    };
    assert!((rate(0) - 52.0).abs() < 0.1);
    assert!((rate(100) - 52.0).abs() < 0.5, "100 partidas apenas mueven");
    assert!(rate(10_000) < 47.0, "10000 partidas mandan pese a las 300000 de fuera");
}

#[test]
fn bans_favor_who_you_will_actually_face() {
    // 1: 53 % pero casi nadie lo juega. 2: 51,5 % y muy popular.
    let mut s = Stats::default();
    s.base = Base::new(&[world(1, 20_000, 10_600, vec![]), world(2, 350_000, 180_250, vec![]), world(3, 1_500_000, 740_000, vec![])]);
    let (c, p) = (catalog(3), Profile::default());
    let e = Engine { stats: &s, champions: &c, profile: &p };
    let ids: Vec<_> = e.suggest_bans(&draft(vec![], vec![]), 5).iter().map(|x| x.champion).collect();
    assert_eq!(ids, vec![2, 1, 3]);
}
