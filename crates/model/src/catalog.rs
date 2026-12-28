use crate::{Champion, ChampionId};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ItemKind {
    Starter,
    Boots,
    Completed,
    #[default]
    Other,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub id: u32,
    pub name: String,
    pub gold: u32,
    pub kind: ItemKind,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Rune {
    pub id: u32,
    pub name: String,
    /// Ruta relativa a `cdn/img/`.
    pub icon: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuneTree {
    pub id: u32,
    pub name: String,
    pub icon: String,
    /// Filas; la primera son las runas clave.
    pub slots: Vec<Vec<Rune>>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Spell {
    pub id: u32,
    pub name: String,
    pub image: String,
}

/// Datos estáticos de un parche.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Catalog {
    /// Versión de Data Dragon, por ejemplo `16.24.1`.
    pub version: String,
    pub champions: BTreeMap<ChampionId, Champion>,
    pub items: BTreeMap<u32, Item>,
    pub trees: Vec<RuneTree>,
    pub spells: BTreeMap<u32, Spell>,
}

impl Catalog {
    /// `false` si alguna runa ya no existe en este parche.
    pub fn has_runes(&self, r: &crate::Runes) -> bool {
        let known = |id: &u32| self.trees.iter().flat_map(|t| t.slots.iter().flatten()).any(|x| x.id == *id)
            || SHARDS.iter().flat_map(|s| s.iter()).any(|s| s.0 == *id);
        r.is_complete() && r.perks.iter().all(known)
    }

    /// `16.24.1` -> `16.24`, igual que en las partidas.
    pub fn patch(&self) -> String {
        patch_of(&self.version)
    }
}

pub fn patch_of(version: &str) -> String {
    version.split('.').take(2).collect::<Vec<_>>().join(".")
}

/// Fragmentos por fila (ofensivo, flexible, defensivo). No están en Data Dragon.
pub const SHARDS: [&[(u32, &str, &str)]; 3] = [
    &[(5008, "Fuerza adaptable", "AdaptiveForce"), (5005, "Velocidad de ataque", "AttackSpeed"), (5007, "Aceleración de habilidad", "CDRScaling")],
    &[(5008, "Fuerza adaptable", "AdaptiveForce"), (5010, "Velocidad de movimiento", "MovementSpeed"), (5001, "Vida por nivel", "HealthPlus")],
    &[(5011, "Vida", "HealthScaling"), (5013, "Tenacidad", "Tenacity"), (5001, "Vida por nivel", "HealthPlus")],
];

/// Unifica copias y evoluciones para no contarlas como objetos distintos.
pub fn normalize_item(id: u32) -> u32 {
    match id {
        3040 => 3003,
        3042 => 3004,
        3121 => 3119,
        2530 => 2526,
        3866 | 3867 | 3869 | 3870 | 3871 | 3876 | 3877 => 3865,
        1107 => 1101,
        1106 => 1102,
        1105 => 1103,
        _ => id,
    }
}
