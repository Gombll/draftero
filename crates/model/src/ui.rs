//! Contrato entre el escritorio y la interfaz.
use crate::*;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub role: Option<Role>,
    pub pool: Vec<ChampionId>,
    /// `LA1` (LAN) y `LA2` (LAS).
    pub platforms: Vec<String>,
    pub flash_on_f: bool,
    pub only_pool: bool,
    pub collect: bool,
    /// Usar las estadísticas públicas de OP.GG como punto de partida.
    pub global: bool,
    /// Carpeta de LoL, solo si la detección automática falla.
    pub lol_dir: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            role: None, pool: vec![], platforms: vec!["LA1".into(), "LA2".into()], flash_on_f: true, only_pool: false,
            collect: true, global: true, lol_dir: String::new(),
        }
    }
}

/// Resumen de OP.GG para un campeón en un rol (todas las regiones y rangos).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Global {
    pub champion: ChampionId,
    pub role: Option<Role>,
    pub games: u32,
    pub wins: u32,
    /// Solo los rivales de línea extremos: (rival, partidas, victorias mías).
    pub versus: Vec<(ChampionId, u32, u32)>,
    /// Solo los mejores compañeros: (aliado, rol, partidas, victorias).
    pub with: Vec<(ChampionId, Role, u32, u32)>,
    pub build: Option<Build>,
    /// Segundos desde 1970 y parche del último detalle; 0 si no se ha pedido.
    pub at: i64,
    pub patch: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GlobalStatus {
    /// Combinaciones de campeón y rol conocidas, y cuántas ya tienen detalle.
    pub seats: u32,
    pub detailed: u32,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CollectorState {
    #[default]
    NoKey,
    Disabled,
    Running,
    /// En partida: no se compite por la red ni la CPU.
    Paused,
    KeyRejected,
    Waiting,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CollectorStatus {
    pub state: CollectorState,
    pub detail: String,
    pub matches: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub draft: Draft,
    /// Rol en uso: el de la partida, el elegido a mano o el de Ajustes.
    pub role: Option<Role>,
    pub picks: Vec<Suggestion>,
    pub bans: Vec<Suggestion>,
    /// Valoración del campeón marcado o fijado.
    pub mine: Option<Suggestion>,
    pub builds: Vec<Build>,
    pub collector: CollectorStatus,
    pub global: GlobalStatus,
    pub patch: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Matchup {
    pub champion: ChampionId,
    /// Desviación en puntos porcentuales frente a lo esperado.
    pub points: f64,
    pub games: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChampionDetail {
    pub games: u32,
    /// Porcentaje de victorias corregido por muestra.
    pub win_rate: f64,
    pub good: Vec<Matchup>,
    pub bad: Vec<Matchup>,
    pub builds: Vec<Build>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayedGame {
    pub id: u64,
    pub champion: ChampionId,
    pub role: Option<Role>,
    pub win: bool,
    pub note: String,
    /// Segundos desde 1970.
    pub at: i64,
}
