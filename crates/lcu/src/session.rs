use model::{Draft, Phase, Role, Slot};
use serde_json::Value;

/// Convierte la sesión en un `Draft`. Los campos de identidad (nombres, puuid)
/// se descartan aquí y no llegan al resto de la app.
pub fn parse_draft(s: &Value, map_id: i64, game_mode: &str) -> Draft {
    let me = s["localPlayerCellId"].as_i64().unwrap_or(-1);
    // Se documenta como matriz de matrices, pero el esquema no lo garantiza.
    let actions: Vec<&Value> = s["actions"].as_array().into_iter().flatten()
        .flat_map(|a| a.as_array().map_or_else(|| vec![a], |v| v.iter().collect())).collect();
    let kind = |a: &Value, k: &str| a["type"].as_str() == Some(k);
    let champ = |v: &Value| v.as_i64().filter(|c| *c > 0).map(|c| c as u32);
    let locked = |cell: i64| actions.iter().any(|a| {
        kind(a, "pick") && a["actorCellId"] == cell && a["completed"] == true && champ(&a["championId"]).is_some()
    });
    let active = |a: &&&Value| a["isInProgress"] == true && a["completed"] != true;

    let slots = |team: &Value, ally: bool| -> Vec<Slot> {
        team.as_array().into_iter().flatten().map(|p| {
            let cell_id = p["cellId"].as_i64().unwrap_or(-1);
            let intent = if ally { champ(&p["championPickIntent"]) } else { None };
            // De un rival solo cuenta lo confirmado: nunca adelantar lo que el
            // cliente aún no enseña.
            let shown = champ(&p["championId"]).filter(|_| ally || locked(cell_id));
            Slot {
                cell_id,
                champion: shown.or(intent),
                role: p["assignedPosition"].as_str().and_then(Role::parse),
                locked: locked(cell_id),
                is_me: ally && cell_id == me,
            }
        }).collect()
    };
    let allies = slots(&s["myTeam"], true);

    let mut bans: Vec<u32> = [&s["bans"]["myTeamBans"], &s["bans"]["theirTeamBans"]].into_iter()
        .filter_map(Value::as_array).flatten().filter_map(champ).collect();
    bans.extend(actions.iter().filter(|a| kind(a, "ban") && a["completed"] == true && a["isAllyAction"] == true)
        .filter_map(|a| champ(&a["championId"])));
    bans.sort_unstable();
    bans.dedup();

    let phase = match s["timer"]["phase"].as_str().unwrap_or("") {
        "PLANNING" => Phase::Planning,
        "FINALIZATION" | "GAME_STARTING" => Phase::Finalization,
        _ if actions.iter().filter(active).any(|a| kind(a, "ban")) => Phase::Ban,
        _ => Phase::Pick,
    };
    let mine = s["myTeam"].as_array().into_iter().flatten().find(|p| p["cellId"] == me);
    let spell = |k: &str| mine.and_then(|p| p[k].as_u64()).unwrap_or(0) as u32;
    Draft {
        phase,
        my_role: allies.iter().find(|a| a.is_me).and_then(|a| a.role),
        my_turn: actions.iter().filter(active).any(|a| a["actorCellId"] == me),
        time_left_ms: s["timer"]["adjustedTimeLeftInPhase"].as_i64().unwrap_or(0).max(0) as u64,
        spells: [spell("spell1Id"), spell("spell2Id")],
        supported: map_id == 11 && game_mode == "CLASSIC" && s["benchEnabled"] != true,
        enemies: slots(&s["theirTeam"], false),
        allies,
        bans,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn full_draft() {
        let d = parse_draft(&fakelcu::session(2), 11, "CLASSIC");
        assert_eq!((d.phase, d.my_role, d.my_turn, d.supported), (Phase::Pick, Some(Role::Middle), true, true));
        assert_eq!(d.bans, vec![55, 238]);
        assert_eq!(d.allies[0].champion, Some(54));
        assert!(d.allies[0].locked);
        // El jungla solo ha marcado intención.
        assert_eq!((d.allies[1].champion, d.allies[1].locked), (Some(64), false));
        assert_eq!(d.enemies.iter().filter(|e| e.champion.is_some()).count(), 2);
        assert_eq!(d.spells, [4, 14]);
        assert_eq!(parse_draft(&fakelcu::session(1), 11, "CLASSIC").phase, Phase::Ban);
        assert_eq!(parse_draft(&fakelcu::session(3), 11, "CLASSIC").locked_champion(), Some(103));
    }

    #[test]
    fn unconfirmed_enemy_stays_hidden() {
        let mut v = fakelcu::session(2);
        v["theirTeam"][2]["championId"] = json!(99);
        assert_eq!(parse_draft(&v, 11, "CLASSIC").enemies[2].champion, None);
    }

    #[test]
    fn never_leaks_identity() {
        let text = serde_json::to_string(&parse_draft(&fakelcu::session(3), 11, "CLASSIC")).unwrap();
        assert!(!text.contains("secreto") && !text.contains("Oculto"));
    }

    #[test]
    fn tolerates_garbage_and_other_modes() {
        for v in [json!({}), json!(null), json!({"actions": 3, "myTeam": "x", "bans": []}), json!({"actions": [{"type": "ban"}], "myTeam": [null]})] {
            parse_draft(&v, 11, "CLASSIC");
        }
        assert!(!parse_draft(&fakelcu::session(2), 12, "ARAM").supported);
    }
}
