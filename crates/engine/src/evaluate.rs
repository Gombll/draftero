//! Comprueba el modelo con partidas que no vio.
use crate::{Engine, Profile, Stats, TeamLine};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug)]
pub struct Report {
    pub trained: usize,
    pub tested: usize,
    /// Pérdida logarítmica; 0,6931 equivale a lanzar una moneda.
    pub loss: f64,
    pub coin: f64,
    pub accuracy: f64,
}

/// `games` en orden cronológico: entrena con las primeras y prueba con las últimas.
pub fn evaluate(games: &[([TeamLine; 2], f64)], train: f64) -> Report {
    let cut = (games.len() as f64 * train) as usize;
    let mut stats = Stats::default();
    for (t, w) in &games[..cut] {
        stats.add_match(t, *w);
    }
    let (champions, profile) = (BTreeMap::new(), Profile::default());
    let e = Engine { stats: &stats, champions: &champions, profile: &profile };
    let test = &games[cut..];
    let (mut loss, mut hits) = (0.0, 0);
    for (t, _) in test {
        let p = e.predict(&t[0].seats, &t[1].seats).clamp(1e-6, 1.0 - 1e-6);
        loss -= if t[0].win { p.ln() } else { (1.0 - p).ln() };
        hits += usize::from((p > 0.5) == t[0].win);
    }
    let n = test.len().max(1) as f64;
    Report { trained: cut, tested: test.len(), loss: loss / n, coin: std::f64::consts::LN_2, accuracy: hits as f64 / n }
}

#[cfg(test)]
mod tests {
    use super::*;
    use model::Role;

    struct Rng(u64);
    impl Rng {
        fn u(&mut self) -> f64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 >> 11) as f64 / (1u64 << 53) as f64
        }
        fn normal(&mut self) -> f64 {
            (-2.0 * (1.0 - self.u()).ln()).sqrt() * (std::f64::consts::TAU * self.u()).cos()
        }
    }

    /// Mundo sintético: 40 campeones por rol, fuerza ±2 pp, línea ±3 pp.
    fn world(n: usize, seed: u64, signal: f64) -> (Vec<([TeamLine; 2], f64)>, f64) {
        let mut best = 0.0;
        let mut r = Rng(seed);
        let power: Vec<f64> = (0..200).map(|_| r.normal() * 0.08 * signal).collect();
        let lane: Vec<f64> = (0..5 * 40 * 40).map(|_| r.normal() * 0.12 * signal).collect();
        let games = (0..n).map(|_| {
            let mut pick = |role: usize| role * 40 + (r.u() * r.u() * 40.0) as usize;
            let a: Vec<usize> = (0..5).map(&mut pick).collect();
            let b: Vec<usize> = (0..5).map(&mut pick).collect();
            let x: f64 = (0..5).map(|i| {
                let (p, q) = (a[i] % 40, b[i] % 40);
                power[a[i]] - power[b[i]] + lane[i * 1600 + p * 40 + q] - lane[i * 1600 + q * 40 + p]
            }).sum();
            let p = 1.0 / (1.0 + (-x).exp());
            // Pérdida de quien conociera la verdad: el techo alcanzable.
            best -= (p * p.ln() + (1.0 - p) * (1.0 - p).ln()) / n as f64;
            let win = r.u() < p;
            let line = |v: &[usize], win| TeamLine { seats: v.iter().zip(Role::ALL).map(|(c, r)| (*c as u32 + 1, r)).collect(), win };
            ([line(&a, win), line(&b, !win)], 1.0)
        }).collect();
        (games, best)
    }

    #[test]
    fn beats_a_coin_when_there_is_signal_and_stays_calm_when_not() {
        // 20 000 partidas de prueba: error de ±0,001 en la pérdida.
        let run = |train: usize, seed, signal| {
            let (games, best) = world(train + 20_000, seed, signal);
            (evaluate(&games, train as f64 / games.len() as f64), best)
        };
        for (train, seed, gain) in [(1_500, 9, -0.002), (10_000, 7, 0.003), (30_000, 5, 0.007)] {
            let (r, best) = run(train, seed, 1.0);
            println!("señal {train}: {:.4} (moneda {:.4}, techo {best:.4}) acierto {:.3}", r.loss, r.coin, r.accuracy);
            // Con pocas partidas basta con no engañar; con más, hay que ganar.
            assert!(r.coin - r.loss > gain, "{train}: {r:?}");
        }
        let (noise, _) = run(10_000, 7, 0.0);
        println!("ruido: {:.4}", noise.loss);
        assert!(noise.loss < noise.coin + 0.006, "exceso de confianza con ruido: {noise:?}");
    }
}
