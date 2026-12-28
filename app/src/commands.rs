use crate::state::App;
use model::*;
use serde::Serialize;
use std::sync::Arc;
use tauri::{LogicalSize, State, WebviewWindow};

type Reply<T> = Result<T, String>;
type Shared<'a> = State<'a, Arc<App>>;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Boot {
    catalog: Option<Catalog>,
    error: Option<String>,
    settings: Settings,
    has_key: bool,
}

#[tauri::command]
pub fn boot(app: Shared) -> Boot {
    let (catalog, error, settings, has_key) = app.boot();
    Boot { catalog, error, settings, has_key }
}

#[tauri::command]
pub fn snapshot(app: Shared) -> Snapshot {
    app.snapshot()
}

/// Única vía de escritura en el cliente, y solo responde a un clic.
#[tauri::command]
pub async fn export(app: Shared<'_>, build: Build, parts: Vec<ExportPart>) -> Reply<Vec<ExportResult>> {
    let client = app.client().ok_or("Abre el cliente de LoL para exportar")?;
    let name = app.catalog().champions.get(&build.champion).map(|c| c.name.clone()).ok_or("Campeón desconocido")?;
    Ok(client.export(&build, &name, &parts, app.flash_on_f()).await)
}

#[tauri::command]
pub async fn save_settings(app: Shared<'_>, settings: Settings) -> Reply<()> {
    let reload = app.save_settings(settings)?;
    app.refresh(reload).await;
    Ok(())
}

#[tauri::command]
pub fn set_key(app: Shared, key: String) -> Reply<()> {
    let key = key.trim().to_owned();
    if !key.starts_with("RGAPI-") || key.len() < 20 {
        return Err("La clave debe empezar por RGAPI-".into());
    }
    app.set_key(Some(key))
}

#[tauri::command]
pub fn clear_key(app: Shared) -> Reply<()> {
    app.set_key(None)
}

#[tauri::command]
pub async fn set_role(app: Shared<'_>, role: Option<Role>) -> Reply<()> {
    app.set_role(role);
    app.refresh(false).await;
    Ok(())
}

#[tauri::command]
pub async fn champion(app: Shared<'_>, id: ChampionId, role: Role) -> Reply<ChampionDetail> {
    let app = app.inner().clone();
    tauri::async_runtime::spawn_blocking(move || app.champion(id, role)).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub fn my_builds(app: Shared) -> Reply<Vec<Build>> {
    app.db.lock().unwrap().custom_builds(None).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn save_build(app: Shared<'_>, build: Build) -> Reply<i64> {
    if !build.runes.is_complete() {
        return Err("Completa todas las runas".into());
    }
    let id = app.db.lock().unwrap().save_build(&build).map_err(|e| e.to_string())?;
    app.refresh(false).await;
    Ok(id)
}

#[tauri::command]
pub async fn delete_build(app: Shared<'_>, id: i64) -> Reply<()> {
    app.db.lock().unwrap().delete_build(id).map_err(|e| e.to_string())?;
    app.refresh(false).await;
    Ok(())
}

#[tauri::command]
pub fn history(app: Shared) -> Reply<Vec<PlayedGame>> {
    app.db.lock().unwrap().games().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn set_note(app: Shared, id: u64, note: String) -> Reply<()> {
    let note: String = note.chars().take(500).collect();
    app.db.lock().unwrap().set_note(id, &note).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn set_compact(window: WebviewWindow, on: bool) -> Reply<()> {
    let size = if on { LogicalSize::new(430.0, 720.0) } else { LogicalSize::new(1180.0, 760.0) };
    window.set_size(size).and_then(|_| window.set_always_on_top(on)).map_err(|e| e.to_string())
}
