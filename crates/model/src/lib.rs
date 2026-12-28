//! Tipos compartidos por el escritorio, el motor y la interfaz.
use serde::{Deserialize, Serialize};

pub type ChampionId = u32;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Role {
    Top,
    Jungle,
    Middle,
    Bottom,
    Utility,
}

impl Role {
    pub const ALL: [Role; 5] = [Role::Top, Role::Jungle, Role::Middle, Role::Bottom, Role::Utility];

    pub fn index(self) -> usize {
        self as usize
    }

    /// La LCU usa minúsculas ("utility") y match-v5 mayúsculas ("UTILITY").
    pub fn parse(s: &str) -> Option<Role> {
        match s.to_ascii_uppercase().as_str() {
            "TOP" => Some(Role::Top),
            "JUNGLE" => Some(Role::Jungle),
            "MIDDLE" | "MID" => Some(Role::Middle),
            "BOTTOM" | "BOT" => Some(Role::Bottom),
            "UTILITY" | "SUPPORT" => Some(Role::Utility),
            _ => None,
        }
    }

    pub fn code(self) -> &'static str {
        ["TOP", "JUNGLE", "MIDDLE", "BOTTOM", "UTILITY"][self.index()]
    }

    pub fn label(self) -> &'static str {
        ["Superior", "Jungla", "Central", "Inferior", "Soporte"][self.index()]
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Damage {
    #[default]
    Physical,
    Magic,
    Mixed,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Champion {
    pub id: ChampionId,
    /// Clave de Data Dragon, usada en las URL de imagen.
    pub key: String,
    pub name: String,
    pub damage: Damage,
    /// De 0 a 3.
    pub durability: u8,
    /// De 0 a 3.
    pub crowd_control: u8,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Phase {
    /// El cliente de LoL no está abierto.
    #[default]
    Offline,
    /// Cliente abierto, fuera de la selección.
    Idle,
    Planning,
    Ban,
    Pick,
    Finalization,
    InGame,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Slot {
    pub cell_id: i64,
    /// Campeón elegido o marcado; `None` si todavía no se ve.
    pub champion: Option<ChampionId>,
    pub role: Option<Role>,
    pub locked: bool,
    pub is_me: bool,
}

/// Estado visible de la selección. A propósito no contiene nombres ni
/// identificadores de jugadores: Riot prohíbe revelar a quien está oculto.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Draft {
    pub phase: Phase,
    pub allies: Vec<Slot>,
    pub enemies: Vec<Slot>,
    pub bans: Vec<ChampionId>,
    pub my_role: Option<Role>,
    pub my_turn: bool,
    pub time_left_ms: u64,
    /// Hechizos seleccionados ahora mismo (D, F).
    pub spells: [u32; 2],
    /// `false` en modos sin Grieta del Invocador o con reglas propias.
    pub supported: bool,
}

impl Draft {
    pub fn me(&self) -> Option<&Slot> {
        self.allies.iter().find(|s| s.is_me)
    }
    pub fn locked_champion(&self) -> Option<ChampionId> {
        self.me().filter(|s| s.locked).and_then(|s| s.champion)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Confidence {
    None,
    Low,
    Medium,
    High,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ReasonKind {
    Patch,
    Matchup,
    Synergy,
    Composition,
    Risk,
    Personal,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Reason {
    pub kind: ReasonKind,
    pub text: String,
    /// Aporte en puntos porcentuales aproximados (positivo ayuda).
    pub points: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Suggestion {
    pub champion: ChampionId,
    /// Índice de 0 a 100; 50 es neutro. No es una promesa de victoria.
    pub score: f64,
    pub games: u32,
    pub confidence: Confidence,
    pub in_pool: bool,
    pub reasons: Vec<Reason>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Runes {
    pub primary_style: u32,
    pub sub_style: u32,
    /// 4 primarias, 2 secundarias y 3 fragmentos, en ese orden.
    pub perks: Vec<u32>,
}

impl Runes {
    pub fn is_complete(&self) -> bool {
        self.primary_style != 0
            && self.sub_style != 0
            && self.primary_style != self.sub_style
            && self.perks.len() == 9
            && self.perks.iter().all(|p| *p != 0)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BuildKind {
    #[default]
    Standard,
    VersusComp,
    Alternative,
    Custom,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Build {
    /// Solo las builds propias tienen id.
    pub id: Option<i64>,
    pub kind: BuildKind,
    pub title: String,
    pub champion: ChampionId,
    pub role: Option<Role>,
    pub runes: Runes,
    pub spells: [u32; 2],
    pub starter: Vec<u32>,
    pub boots: Option<u32>,
    pub core: Vec<u32>,
    pub situational: Vec<u32>,
    /// 1=Q 2=W 3=E 4=R, por nivel.
    pub skills: Vec<u8>,
    pub games: u32,
    pub wins: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ExportPart {
    Runes,
    Items,
    Spells,
}

/// Resultado por elemento: exportar es parcial, nunca "todo o nada".
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportResult {
    pub part: ExportPart,
    pub ok: bool,
    pub message: String,
}

mod catalog;
mod ui;
pub use catalog::*;
pub use ui::*;
