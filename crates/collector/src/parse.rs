//! De la respuesta de match-v5 a filas propias.
use data::{MatchRow, Part};
use model::*;
use serde_json::Value;
use std::collections::HashMap;

const MIN_SECONDS: i64 = 300;

fn num(v: &Value) -> u32 {
    v.as_u64().unwrap_or(0) as u32
}

/// `None` si la partida no sirve: otra cola, remake o roles incompletos.
pub fn parse_match(v: &Value, catalog: &Catalog) -> Option<MatchRow> {
    let info = &v["info"];
    let secs = info["gameDuration"].as_i64()?;
    if info["queueId"] != 420 || info["mapId"] != 11 || secs < MIN_SECONDS {
        return None;
    }
    let people = info["participants"].as_array().filter(|p| p.len() == 10)?;
    if people.iter().any(|p| p["gameEndedInEarlySurrender"] == true) {
        return None;
    }
    let mut parts = vec![];
    let mut seen = [[false; 5]; 2];
    for p in people {
        let team = match p["teamId"].as_i64()? { 100 => 0u8, 200 => 1, _ => return None };
        let role = Role::parse(p["teamPosition"].as_str()?)?;
        if std::mem::replace(&mut seen[team as usize][role.index()], true) {
            return None;
        }
        let perks = &p["perks"];
        let style = |i: usize| &perks["styles"][i];
        let mut ids: Vec<u32> = (0..2).flat_map(|i| style(i)["selections"].as_array().into_iter().flatten().map(|s| num(&s["perk"]))).collect();
        ids.extend(["offense", "flex", "defense"].map(|k| num(&perks["statPerks"][k])));

        let finals: Vec<u32> = (0..6).map(|i| format!("item{i}")).chain(["roleBoundItem".into()])
            .map(|k| normalize_item(num(&p[k.as_str()]))).filter(|i| *i != 0).collect();
        let kind = |i: &u32| catalog.items.get(i).map(|x| x.kind);
        let mut items: Vec<u32> = finals.iter().copied().filter(|i| kind(i) == Some(ItemKind::Completed)).collect();
        items.dedup();
        parts.push(Part {
            team, role: Some(role), champion: num(&p["championId"]),
            spells: [num(&p["summoner1Id"]), num(&p["summoner2Id"])],
            runes: Runes { primary_style: num(&style(0)["style"]), sub_style: num(&style(1)["style"]), perks: ids },
            items, ordered: false, boots: finals.iter().copied().find(|i| kind(i) == Some(ItemKind::Boots)),
            starter: vec![], skills: vec![],
        });
    }
    Some(MatchRow {
        id: v["metadata"]["matchId"].as_str()?.into(),
        patch: patch_of(info["gameVersion"].as_str()?),
        created: info["gameCreation"].as_i64().unwrap_or(0) / 1000,
        blue_win: people.iter().find(|p| p["teamId"] == 100)?["win"].as_bool()?,
        parts,
    })
}

/// Completa inicio, orden de compra y habilidades con la línea de tiempo.
pub fn apply_timeline(row: &mut MatchRow, m: &Value, timeline: &Value, catalog: &Catalog) {
    // participantId -> posición en `parts` (mismo orden que participants).
    let order: HashMap<u64, usize> = m["info"]["participants"].as_array().into_iter().flatten().enumerate()
        .filter_map(|(i, p)| Some((p["participantId"].as_u64()?, i))).collect();
    let mut bought: Vec<Vec<(i64, u32)>> = vec![vec![]; row.parts.len()];
    for e in timeline["info"]["frames"].as_array().into_iter().flatten().flat_map(|f| f["events"].as_array().into_iter().flatten()) {
        let Some(&i) = e["participantId"].as_u64().and_then(|p| order.get(&p)).filter(|i| **i < bought.len()) else { continue };
        let at = e["timestamp"].as_i64().unwrap_or(0);
        match e["type"].as_str() {
            Some("ITEM_PURCHASED") => bought[i].push((at, num(&e["itemId"]))),
            // beforeId = 0 deshace una venta; esa no estaba en la lista.
            Some("ITEM_UNDO") => {
                let id = num(&e["beforeId"]);
                if let Some(k) = bought[i].iter().rposition(|b| b.1 == id).filter(|_| id != 0) {
                    bought[i].remove(k);
                }
            }
            Some("SKILL_LEVEL_UP") if e["levelUpType"].as_str().is_none_or(|t| t == "NORMAL") => {
                let slot = num(&e["skillSlot"]) as u8;
                if (1..=4).contains(&slot) && row.parts[i].skills.len() < 18 {
                    row.parts[i].skills.push(slot);
                }
            }
            _ => {}
        }
    }
    for (p, list) in row.parts.iter_mut().zip(bought) {
        let mut items: Vec<u32> = vec![];
        for (at, id) in list {
            let id = normalize_item(id);
            let kind = catalog.items.get(&id).map_or(ItemKind::Other, |i| i.kind);
            // Antes de que salgan los súbditos es la compra inicial.
            if at < 60_000 && kind == ItemKind::Starter {
                p.starter.push(id);
            }
            if kind == ItemKind::Completed && !items.contains(&id) {
                items.push(id);
            }
        }
        p.starter.sort_unstable();
        // Las transformaciones no siempre generan compra: no perder objetos finales.
        for id in &p.items {
            if !items.contains(id) {
                items.push(*id);
            }
        }
        if !items.is_empty() {
            p.items = items;
            p.ordered = true;
        }
    }
}
