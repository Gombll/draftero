use serde_json::Value;
use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("sin conexión con Riot")]
    Http(#[from] reqwest::Error),
    #[error("Riot rechazó la clave")]
    Key,
    #[error("no encontrado")]
    NotFound,
    #[error("Riot respondió {0}")]
    Status(u16),
    #[error("error en la base local: {0}")]
    Db(String),
}

/// Ventanas deslizantes con margen: nunca se apura el límite de la clave.
struct Limiter {
    rules: Vec<(usize, Duration)>,
    sent: VecDeque<Instant>,
    blocked_until: Option<Instant>,
}

impl Default for Limiter {
    fn default() -> Self {
        Self { rules: vec![(18, Duration::from_secs(1)), (96, Duration::from_secs(120))], sent: VecDeque::new(), blocked_until: None }
    }
}

impl Limiter {
    /// Reserva un turno o devuelve cuánto falta para el siguiente.
    fn take(&mut self, now: Instant) -> Result<(), Duration> {
        if let Some(t) = self.blocked_until.filter(|t| *t > now) {
            return Err(t - now);
        }
        let longest = self.rules.iter().map(|r| r.1).max().unwrap_or_default();
        while self.sent.front().is_some_and(|t| now.duration_since(*t) >= longest) {
            self.sent.pop_front();
        }
        let wait = self.rules.iter().filter_map(|(max, window)| {
            let nth = self.sent.iter().rev().nth(max.checked_sub(1)?)?;
            (*window).checked_sub(now.duration_since(*nth)).filter(|d| !d.is_zero())
        }).max();
        match wait {
            Some(d) => Err(d),
            None => {
                self.sent.push_back(now);
                Ok(())
            }
        }
    }

    /// Adopta los límites que anuncia Riot (`20:1,100:120`), menos un 5 %.
    fn learn(&mut self, header: &str) {
        let rules: Vec<_> = header.split(',').filter_map(|r| {
            let (n, s) = r.split_once(':')?;
            let n: usize = n.trim().parse().ok()?;
            Some(((n * 95 / 100).max(1), Duration::from_secs(s.trim().parse().ok()?)))
        }).collect();
        if !rules.is_empty() {
            self.rules = rules;
        }
    }
}

pub struct Riot {
    http: reqwest::Client,
    key: String,
    /// Solo pruebas: sustituye todos los servidores.
    base: Option<String>,
    limits: Mutex<HashMap<String, Limiter>>,
}

impl Riot {
    pub fn new(key: &str, base: Option<String>) -> Result<Self, Error> {
        let http = reqwest::Client::builder().timeout(Duration::from_secs(15)).https_only(base.is_none()).build()?;
        Ok(Self { http, key: key.trim().to_owned(), base, limits: Mutex::default() })
    }

    /// `host`: `la1`, `la2` o `americas`; cada uno tiene su propio cupo.
    pub async fn get(&self, host: &str, path: &str) -> Result<Value, Error> {
        let url = match &self.base {
            Some(b) => format!("{b}{path}"),
            None => format!("https://{host}.api.riotgames.com{path}"),
        };
        let mut backoff = Duration::from_secs(2);
        for attempt in 0.. {
            loop {
                let turn = self.limits.lock().unwrap().entry(host.into()).or_default().take(Instant::now());
                match turn {
                    Ok(()) => break,
                    Err(d) => tokio::time::sleep(d).await,
                }
            }
            let res = self.http.get(&url).header("X-Riot-Token", &self.key).send().await?;
            let header = |k: &str| res.headers().get(k).and_then(|v| v.to_str().ok()).map(str::to_owned);
            if let Some(h) = header("x-app-rate-limit") {
                self.limits.lock().unwrap().entry(host.into()).or_default().learn(&h);
            }
            match res.status().as_u16() {
                200 => return Ok(res.json().await?),
                401 | 403 => return Err(Error::Key),
                404 => return Err(Error::NotFound),
                s @ (429 | 500..=504) if attempt < 4 => {
                    // Un 429 puede venir sin Retry-After: espera creciente.
                    let wait = header("retry-after").and_then(|v| v.parse().ok()).map_or(backoff, Duration::from_secs);
                    backoff *= 2;
                    if s == 429 {
                        self.limits.lock().unwrap().entry(host.into()).or_default().blocked_until = Some(Instant::now() + wait);
                    } else {
                        tokio::time::sleep(wait).await;
                    }
                }
                s => return Err(Error::Status(s)),
            }
        }
        unreachable!()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn limiter_never_exceeds_any_window() {
        let mut l = Limiter::default();
        l.learn("20:1,100:120");
        assert_eq!(l.rules, vec![(19, Duration::from_secs(1)), (95, Duration::from_secs(120))]);
        let start = Instant::now();
        let (mut now, mut sent) = (start, vec![]);
        while now < start + Duration::from_secs(400) {
            match l.take(now) {
                Ok(()) => sent.push(now),
                Err(d) => now += d,
            }
        }
        for (max, window) in [(20, 1), (100, 120)] {
            let window = Duration::from_secs(window);
            for (i, t) in sent.iter().enumerate() {
                assert!(sent[i..].iter().take_while(|x| x.duration_since(*t) < window).count() <= max);
            }
        }
        assert!(sent.len() >= 95 * 3, "aprovecha el cupo: {}", sent.len());
        l.learn("basura");
        assert_eq!(l.rules.len(), 2);
    }
}
