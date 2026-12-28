//! Recorre una selección completa en bucle: `cargo run -p fakelcu`.
//! La app se conecta a él con DRAFTERO_FAKE_PORT=5123 (solo compilación de desarrollo).
use std::time::Duration;
#[tokio::main]
async fn main() {
    let secs = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(8);
    let fixed: Option<u8> = std::env::args().nth(2).and_then(|s| s.parse().ok());
    let f = fakelcu::Fake::start(5123).await;
    f.state.lock().unwrap().mastery = serde_json::json!([{"championId": 103, "championPoints": 180000}, {"championId": 61, "championPoints": 60000}, {"championId": 4, "championPoints": 20000}]);
    println!("cliente simulado en 127.0.0.1:{}", f.port);
    loop {
        for step in fixed.map_or(0..=3, |s| s..=s) {
            f.set_session(fakelcu::session(step));
            f.set_phase("ChampSelect");
            tokio::time::sleep(Duration::from_secs(secs)).await;
        }
        if fixed.is_none() {
            f.set_phase("InProgress");
            tokio::time::sleep(Duration::from_secs(secs)).await;
            f.set_phase("None");
            tokio::time::sleep(Duration::from_secs(secs)).await;
        }
    }
}
