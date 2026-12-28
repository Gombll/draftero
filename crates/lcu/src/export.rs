use crate::{Error, Lcu};
use model::{Build, ExportPart, ExportResult};
use serde_json::{json, Value};

/// Marca de lo que crea la app. Nada sin esta marca se modifica ni se borra.
const PAGE_PREFIX: &str = "Draftero";
const SET_PREFIX: &str = "draftero-";
const MAX_SETS: usize = 20;
const FLASH: u32 = 4;

/// Coloca los hechizos respetando dónde los lleva el jugador.
pub fn order_spells(wanted: [u32; 2], current: [u32; 2], flash_on_f: bool) -> [u32; 2] {
    let [a, b] = wanted;
    let swapped = [b, a];
    if a == FLASH || b == FLASH {
        let on_f = match current {
            [FLASH, _] => false,
            [_, FLASH] => true,
            _ => flash_on_f,
        };
        return if (b == FLASH) == on_f { wanted } else { swapped };
    }
    if current[0] == b || current[1] == a { swapped } else { wanted }
}

impl Lcu {
    /// Exporta solo lo pedido y siempre a raíz de un clic del jugador.
    pub async fn export(&self, build: &Build, champion_name: &str, parts: &[ExportPart], flash_on_f: bool) -> Vec<ExportResult> {
        let mut out = vec![];
        for part in parts {
            let (res, done) = match part {
                ExportPart::Runes => (self.export_runes(build, champion_name).await, "Runas listas"),
                ExportPart::Items => (self.export_items(build, champion_name).await, "Objetos en la tienda"),
                ExportPart::Spells => (self.export_spells(build, flash_on_f).await, "Hechizos listos"),
            };
            out.push(match res {
                Ok(()) => ExportResult { part: *part, ok: true, message: done.into() },
                Err(e) => ExportResult { part: *part, ok: false, message: e.to_string() },
            });
        }
        out
    }

    async fn export_runes(&self, build: &Build, name: &str) -> Result<(), Error> {
        if !build.runes.is_complete() {
            return Err(Error::Refused("Esta build no tiene una página de runas completa".into()));
        }
        let pages = self.get("/lol-perks/v1/pages").await?;
        let own = pages.as_array().into_iter().flatten()
            .find(|p| p["name"].as_str().is_some_and(|n| n.starts_with(PAGE_PREFIX)) && p["isDeletable"] == true);
        let mut body = own.cloned().unwrap_or_else(|| json!({}));
        body["name"] = json!(format!("{PAGE_PREFIX} · {name}"));
        body["primaryStyleId"] = json!(build.runes.primary_style);
        body["subStyleId"] = json!(build.runes.sub_style);
        body["selectedPerkIds"] = json!(build.runes.perks);
        body["current"] = json!(true);

        let id = match own.and_then(|p| p["id"].as_i64()) {
            Some(id) => {
                self.put(&format!("/lol-perks/v1/pages/{id}"), &body).await?;
                id
            }
            None => {
                let inv = self.get("/lol-perks/v1/inventory").await?;
                if inv["canAddCustomPage"] == false {
                    return Err(Error::Refused("No te quedan páginas de runas libres. Borra una en el cliente y vuelve a exportar".into()));
                }
                self.post("/lol-perks/v1/pages", &body).await?["id"].as_i64()
                    .ok_or_else(|| Error::Refused("El cliente no confirmó la página de runas".into()))?
            }
        };
        self.put("/lol-perks/v1/currentpage", &json!(id)).await?;

        // El cliente puede corregir runas no válidas sin avisar.
        let after = self.get("/lol-perks/v1/pages").await?;
        let saved = after.as_array().into_iter().flatten().find(|p| p["id"] == id).map(|p| &p["selectedPerkIds"]);
        if saved != Some(&json!(build.runes.perks)) {
            return Err(Error::Refused("El cliente cambió alguna runa. Revísalas antes de jugar".into()));
        }
        Ok(())
    }

    async fn export_items(&self, build: &Build, name: &str) -> Result<(), Error> {
        let blocks: Vec<Value> = [
            ("Inicio", build.starter.clone()),
            ("Botas", build.boots.into_iter().collect()),
            ("Núcleo, en orden", build.core.clone()),
            ("Según la partida", build.situational.clone()),
        ].into_iter().filter(|(_, v)| !v.is_empty()).map(|(title, ids)| {
            let mut items: Vec<(u32, u32)> = vec![];
            for id in ids {
                match items.iter_mut().find(|i| i.0 == id) {
                    Some(i) => i.1 += 1,
                    None => items.push((id, 1)),
                }
            }
            json!({"type": title, "items": items.iter().map(|(id, n)| json!({"id": id.to_string(), "count": n})).collect::<Vec<_>>()})
        }).collect();
        if blocks.is_empty() {
            return Err(Error::Refused("Esta build no tiene objetos".into()));
        }

        let summoner = self.get("/lol-summoner/v1/current-summoner").await?["summonerId"].as_u64()
            .ok_or_else(|| Error::Refused("El cliente aún no ha cargado tu cuenta".into()))?;
        let path = format!("/lol-item-sets/v1/item-sets/{summoner}/sets");
        // PUT reemplaza la colección entera: se conserva todo lo que no es nuestro.
        let mut all = self.get(&path).await?;
        if !all.is_object() {
            return Err(Error::Refused("No pude leer tus conjuntos de objetos, así que no los toqué".into()));
        }
        if all["itemSets"].is_null() {
            all["itemSets"] = json!([]);
        }
        let sets = all["itemSets"].as_array_mut()
            .ok_or_else(|| Error::Refused("No pude leer tus conjuntos de objetos, así que no los toqué".into()))?;
        let uid = format!("{SET_PREFIX}{}", build.champion);
        let ours = |s: &Value| s["uid"].as_str().is_some_and(|u| u.starts_with(SET_PREFIX));
        sets.retain(|s| s["uid"] != uid.as_str());
        while sets.len() >= MAX_SETS {
            let Some(old) = sets.iter().position(ours) else {
                return Err(Error::Refused("Tienes 20 conjuntos de objetos, el máximo. Borra uno en el cliente".into()));
            };
            sets.remove(old);
        }
        let title: String = format!("{PAGE_PREFIX} · {name} · {}", build.title).chars().take(75).collect();
        sets.push(json!({
            "uid": uid, "title": title, "type": "custom", "map": "any", "mode": "any", "sortrank": 0, "startedFrom": "blank",
            "associatedChampions": [build.champion], "associatedMaps": [11], "preferredItemSlots": [], "blocks": blocks,
        }));
        self.put(&path, &all).await?;
        Ok(())
    }

    async fn export_spells(&self, build: &Build, flash_on_f: bool) -> Result<(), Error> {
        if build.spells.contains(&0) || build.spells[0] == build.spells[1] {
            return Err(Error::Refused("Esta build no tiene dos hechizos".into()));
        }
        let session = self.get("/lol-champ-select/v1/session").await
            .map_err(|e| if matches!(e, Error::Status(404, _)) { Error::Refused("Los hechizos solo se pueden cambiar en la selección".into()) } else { e })?;
        let now = crate::parse_draft(&session, 11, "CLASSIC").spells;
        let [a, b] = order_spells(build.spells, now, flash_on_f);
        self.patch("/lol-champ-select/v1/session/my-selection", &json!({"spell1Id": a, "spell2Id": b})).await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::order_spells;
    #[test]
    fn keeps_flash_key() {
        assert_eq!(order_spells([4, 14], [14, 4], false), [14, 4]);
        assert_eq!(order_spells([14, 4], [4, 12], true), [4, 14]);
        assert_eq!(order_spells([4, 14], [6, 7], true), [14, 4]);
        assert_eq!(order_spells([4, 14], [6, 7], false), [4, 14]);
        assert_eq!(order_spells([6, 14], [14, 4], false), [14, 6]);
    }
}
