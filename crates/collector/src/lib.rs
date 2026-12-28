//! Datos externos: catálogo del parche, partidas de la API oficial de Riot y
//! estadísticas del servidor público de OP.GG.
mod catalog;
mod crawl;
mod opgg;
mod parse;
mod riot;

pub use catalog::load as load_catalog;
pub use crawl::{run, Control, Step};
pub use opgg::{run as run_global, News};
pub use riot::{Error, Riot};
