use base64::Engine as _;
use serde::Serialize;
use serde_json::Value;
use std::time::Duration;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("no hay conexión con el cliente de LoL")]
    Http(#[from] reqwest::Error),
    #[error("el cliente de LoL respondió {0}: {1}")]
    Status(u16, String),
    #[error("{0}")]
    Refused(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Endpoint {
    pub port: u16,
    pub auth: String,
    /// Solo el simulador usa texto plano.
    pub tls: bool,
}

impl Endpoint {
    pub fn new(port: u16, password: &str, tls: bool) -> Self {
        let token = base64::engine::general_purpose::STANDARD.encode(format!("riot:{password}"));
        Self { port, auth: format!("Basic {token}"), tls }
    }

    /// Formato: `LeagueClient:pid:puerto:contraseña:https`.
    pub fn from_lockfile(text: &str) -> Option<Self> {
        let parts: Vec<_> = text.trim().split(':').collect();
        match parts[..] {
            [_, _, port, password, "https"] if !password.is_empty() => Some(Self::new(port.parse().ok()?, password, true)),
            _ => None,
        }
    }

    pub fn ws_url(&self) -> String {
        format!("{}://127.0.0.1:{}/", if self.tls { "wss" } else { "ws" }, self.port)
    }
}

#[derive(Clone)]
pub struct Lcu {
    http: reqwest::Client,
    base: String,
    auth: String,
}

impl Lcu {
    pub fn new(e: &Endpoint) -> Result<Self, Error> {
        // El certificado del cliente es autofirmado. Aceptarlo es seguro solo
        // porque la dirección está fijada a 127.0.0.1 y no se siguen redirecciones.
        let http = reqwest::Client::builder()
            .danger_accept_invalid_certs(true)
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(5))
            .build()?;
        let scheme = if e.tls { "https" } else { "http" };
        Ok(Self { http, base: format!("{scheme}://127.0.0.1:{}", e.port), auth: e.auth.clone() })
    }

    async fn send(&self, method: reqwest::Method, path: &str, body: Option<&(impl Serialize + ?Sized)>) -> Result<Value, Error> {
        let mut req = self.http.request(method, format!("{}{path}", self.base)).header("Authorization", &self.auth);
        if let Some(b) = body {
            req = req.json(b);
        }
        let res = req.send().await?;
        let status = res.status();
        let text = res.text().await?;
        if !status.is_success() {
            let msg = serde_json::from_str::<Value>(&text).ok()
                .and_then(|v| v["message"].as_str().map(str::to_owned)).unwrap_or_default();
            return Err(Error::Status(status.as_u16(), msg));
        }
        Ok(serde_json::from_str(&text).unwrap_or(Value::Null))
    }

    pub async fn get(&self, path: &str) -> Result<Value, Error> {
        self.send(reqwest::Method::GET, path, None::<&()>).await
    }
    // Las escrituras no salen de este crate.
    pub(crate) async fn post(&self, path: &str, body: &Value) -> Result<Value, Error> {
        self.send(reqwest::Method::POST, path, Some(body)).await
    }
    pub(crate) async fn put(&self, path: &str, body: &Value) -> Result<Value, Error> {
        self.send(reqwest::Method::PUT, path, Some(body)).await
    }
    pub(crate) async fn patch(&self, path: &str, body: &Value) -> Result<Value, Error> {
        self.send(reqwest::Method::PATCH, path, Some(body)).await
    }

    /// Puntos de maestría de la cuenta conectada.
    pub async fn mastery(&self) -> Result<Vec<(u32, u32)>, Error> {
        let v = self.get("/lol-champion-mastery/v1/local-player/champion-mastery").await?;
        Ok(v.as_array().into_iter().flatten()
            .filter_map(|m| Some((m["championId"].as_u64()? as u32, m["championPoints"].as_u64()? as u32)))
            .collect())
    }

    pub async fn pickable(&self) -> Result<Vec<u32>, Error> {
        let v = self.get("/lol-champ-select/v1/pickable-champion-ids").await?;
        Ok(v.as_array().into_iter().flatten().filter_map(|c| Some(c.as_u64()? as u32)).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lockfile() {
        let e = Endpoint::from_lockfile("LeagueClient:1234:50123:prueba:https\n").unwrap();
        assert_eq!((e.port, e.auth.as_str()), (50123, "Basic cmlvdDpwcnVlYmE="));
        for bad in ["", "LeagueClient:1:2", "LeagueClient:1:x:p:https", "LeagueClient:1:2::https"] {
            assert!(Endpoint::from_lockfile(bad).is_none(), "{bad}");
        }
    }
}
