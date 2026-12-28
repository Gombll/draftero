use model::*;
use serde_json::Value;
use std::path::Path;
use std::time::Duration;

const DDRAGON: &str = "https://ddragon.leagueoflegends.com";
const CDRAGON: &str = "https://raw.communitydragon.org/latest/plugins/rcp-be-lol-game-data/global/default/v1/champions";
const STARTERS: [u32; 13] = [1054, 1055, 1056, 1082, 1083, 1086, 1120, 1101, 1102, 1103, 2003, 2031, 3865];
/// Objetos de guardián: pasan el filtro del mapa 11 pero son de ARAM.
const NOT_RIFT: [u32; 4] = [2051, 3112, 3177, 3184];

type AnyError = Box<dyn std::error::Error + Send + Sync>;

/// Devuelve el catálogo del parche actual, o el último guardado sin conexión.
pub async fn load(dir: &Path) -> Result<Catalog, AnyError> {
    let file = dir.join("catalog.json");
    let saved = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice::<Catalog>(&b).ok());
    match download(saved.as_ref()).await {
        Ok(Some(fresh)) => {
            // Escribir y renombrar evita un archivo a medias.
            let tmp = dir.join("catalog.tmp");
            std::fs::write(&tmp, serde_json::to_vec(&fresh)?)?;
            std::fs::rename(tmp, file)?;
            Ok(fresh)
        }
        Ok(None) => saved.ok_or_else(|| "sin catálogo".into()),
        Err(e) => saved.ok_or(e),
    }
}

async fn download(saved: Option<&Catalog>) -> Result<Option<Catalog>, AnyError> {
    let http = reqwest::Client::builder().timeout(Duration::from_secs(20)).https_only(true).build()?;
    let get = |url: String| {
        let http = http.clone();
        async move { http.get(url).send().await?.error_for_status()?.json::<Value>().await }
    };
    let versions = get(format!("{DDRAGON}/api/versions.json")).await?;
    let version = versions[0].as_str().ok_or("lista de versiones vacía")?.to_owned();
    if saved.is_some_and(|s| s.version == version) {
        return Ok(None);
    }
    let file = |name: &str| get(format!("{DDRAGON}/cdn/{version}/data/es_MX/{name}.json"));
    let (champions, items, runes, spells) = tokio::try_join!(file("champion"), file("item"), file("runesReforged"), file("summoner"))?;
    let mut out = Catalog {
        champions: parse_champions(&champions), items: parse_items(&items), trees: parse_runes(&runes), spells: parse_spells(&spells), version,
    };
    if out.champions.is_empty() || out.items.is_empty() || out.trees.is_empty() {
        return Err("el catálogo llegó incompleto".into());
    }
    // Atributos finos de CommunityDragon; si falla quedan los de las etiquetas.
    use futures_util::StreamExt;
    let ids: Vec<u32> = out.champions.keys().copied().collect();
    let extra: Vec<_> = futures_util::stream::iter(ids).map(|id| {
        let r = get(format!("{CDRAGON}/{id}.json"));
        async move { (id, r.await) }
    }).buffer_unordered(8).collect().await;
    for (id, res) in extra {
        if let (Ok(v), Some(c)) = (res, out.champions.get_mut(&id)) {
            refine(c, &v);
        }
    }
    Ok(Some(out))
}

fn refine(c: &mut Champion, v: &Value) {
    c.damage = match v["tacticalInfo"]["damageType"].as_str() {
        Some("kMagic") => Damage::Magic,
        Some("kPhysical") => Damage::Physical,
        Some("kMixed") => Damage::Mixed,
        _ => c.damage,
    };
    let level = |k: &str, old: u8| v["playstyleInfo"][k].as_u64().filter(|x| (1..=3).contains(x)).map_or(old, |x| x as u8);
    c.durability = level("durability", c.durability);
    c.crowd_control = level("crowdControl", c.crowd_control);
}

fn entries(v: &Value) -> impl Iterator<Item = (&String, &Value)> {
    v["data"].as_object().into_iter().flatten()
}
fn text(v: &Value) -> String {
    v.as_str().unwrap_or("").to_owned()
}

fn parse_champions(v: &Value) -> std::collections::BTreeMap<u32, Champion> {
    entries(v).filter_map(|(key, c)| {
        let id: u32 = c["key"].as_str()?.parse().ok()?;
        let tag = |t: &str| c["tags"].as_array().is_some_and(|a| a.iter().any(|x| x == t));
        Some((id, Champion {
            id, key: key.clone(), name: text(&c["name"]),
            damage: if tag("Mage") { Damage::Magic } else { Damage::Physical },
            durability: if tag("Tank") { 3 } else if tag("Fighter") { 2 } else { 1 },
            crowd_control: if tag("Tank") { 3 } else if tag("Support") { 2 } else { 1 },
        }))
    }).collect()
}

fn parse_items(v: &Value) -> std::collections::BTreeMap<u32, Item> {
    let has_tag = |i: &Value, t: &str| i["tags"].as_array().is_some_and(|a| a.iter().any(|x| x == t));
    // Las copias de otros modos empiezan en 100000, aunque digan mapa 11.
    let sold = |id: u32, i: &Value| id < 10_000 && !NOT_RIFT.contains(&id) && i["maps"]["11"] == true && i["gold"]["purchasable"] == true
        && i["inStore"] != false && i["requiredChampion"].as_str().is_none_or(str::is_empty);
    let all: std::collections::BTreeMap<u32, &Value> = entries(v).filter_map(|(k, i)| Some((k.parse().ok()?, i))).collect();
    all.iter().filter(|(id, i)| **id < 10_000 && i["maps"]["11"] == true).map(|(&id, i)| {
        let gold = i["gold"]["total"].as_u64().unwrap_or(0) as u32;
        let upgrades = i["into"].as_array().into_iter().flatten()
            .filter_map(|x| x.as_str()?.parse::<u32>().ok()).any(|x| all.get(&x).is_some_and(|t| sold(x, t)));
        let kind = if STARTERS.contains(&id) { ItemKind::Starter }
            else if has_tag(i, "Boots") || id == 3172 { if id == 1001 { ItemKind::Other } else { ItemKind::Boots } }
            else if sold(id, i) && i["from"].is_array() && gold >= 1500 && !upgrades { ItemKind::Completed }
            else { ItemKind::Other };
        (id, Item { id, name: text(&i["name"]), gold, kind })
    }).collect()
}

fn parse_runes(v: &Value) -> Vec<RuneTree> {
    v.as_array().into_iter().flatten().map(|t| RuneTree {
        id: t["id"].as_u64().unwrap_or(0) as u32, name: text(&t["name"]), icon: text(&t["icon"]),
        slots: t["slots"].as_array().into_iter().flatten().map(|s| s["runes"].as_array().into_iter().flatten().map(|r| Rune {
            id: r["id"].as_u64().unwrap_or(0) as u32, name: text(&r["name"]), icon: text(&r["icon"]),
        }).collect()).collect(),
    }).collect()
}

fn parse_spells(v: &Value) -> std::collections::BTreeMap<u32, Spell> {
    entries(v).filter(|(_, s)| s["modes"].as_array().is_some_and(|m| m.iter().any(|x| x == "CLASSIC"))).filter_map(|(_, s)| {
        let id = s["key"].as_str()?.parse().ok()?;
        Some((id, Spell { id, name: text(&s["name"]), image: text(&s["image"]["full"]) }))
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Contra los datos reales: `cargo test -p collector -- --ignored`
    #[tokio::test]
    #[ignore]
    async fn real_patch() {
        let dir = std::env::temp_dir().join(format!("draftero-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let c = load(&dir).await.unwrap();
        let count = |k| c.items.values().filter(|i| i.kind == k).count();
        println!("{} | {} campeones, {} completos, {} botas, {} hechizos", c.version, c.champions.len(), count(ItemKind::Completed), count(ItemKind::Boots), c.spells.len());
        println!("mágico {} mixto {} resistentes {}", c.champions.values().filter(|x| x.damage == Damage::Magic).count(),
            c.champions.values().filter(|x| x.damage == Damage::Mixed).count(), c.champions.values().filter(|x| x.durability == 3).count());
        assert!(c.champions.len() >= 170 && (90..130).contains(&count(ItemKind::Completed)) && c.trees.len() == 5);
        assert!(STARTERS.iter().all(|s| c.items.contains_key(s)), "falta un objeto inicial");
        assert_eq!(c.items[&3031].kind, ItemKind::Completed);
        assert!(load(&dir).await.unwrap() == c, "la segunda vez usa lo guardado");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
