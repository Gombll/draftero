//! Conexión con el cliente local de LoL.
//!
//! Lista cerrada de escrituras: página de runas propia, conjunto de objetos
//! propio y hechizos. No hay ni debe haber funciones para aceptar partida,
//! elegir o banear: Riot lo considera actuar en nombre del jugador.
mod client;
mod discover;
mod export;
mod session;
mod watch;

pub use client::{Endpoint, Error, Lcu};
pub use discover::find_endpoint;
pub use export::order_spells;
pub use session::parse_draft;
pub use watch::{watch, LastGame, Update};
