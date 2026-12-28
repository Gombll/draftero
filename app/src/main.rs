#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod commands;
mod state;

use lcu::Update;
use model::*;
use state::App;
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{Emitter, Manager};

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.set_focus();
            }
        }))
        .setup(|app| {
            let dir = data_dir(app)?;
            std::fs::create_dir_all(&dir)?;
            let (wanted_tx, wanted) = tokio::sync::mpsc::unbounded_channel();
            let state = Arc::new(App::open(dir, app.handle().clone(), wanted_tx)?);
            app.manage(state.clone());
            tauri::async_runtime::spawn(start(state, wanted));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::boot, commands::snapshot, commands::export, commands::save_settings, commands::set_key, commands::clear_key,
            commands::set_role, commands::champion, commands::my_builds, commands::save_build, commands::delete_build,
            commands::history, commands::set_note, commands::set_compact
        ])
        .run(tauri::generate_context!())
        .expect("no se pudo iniciar la ventana");
}

fn data_dir(app: &tauri::App) -> tauri::Result<PathBuf> {
    #[cfg(debug_assertions)]
    if let Ok(d) = std::env::var("DRAFTERO_DATA") {
        return Ok(d.into());
    }
    app.path().app_data_dir()
}

async fn start(app: Arc<App>, wanted: tokio::sync::mpsc::UnboundedReceiver<engine::Seat>) {
    // Sin catálogo no hay nombres ni objetos: se insiste hasta tenerlo.
    let catalog = loop {
        match collector::load_catalog(&app.dir).await {
            Ok(c) => break Arc::new(c),
            Err(e) => {
                app.set_boot_error(format!("No pude descargar los datos del parche ({e}). Reintento en unos segundos."));
                tokio::time::sleep(std::time::Duration::from_secs(10)).await;
            }
        }
    };
    app.set_catalog(catalog.clone());
    let _ = app.handle.emit("boot", ());
    app.refresh(true).await;

    let (status_tx, mut status_rx) = tokio::sync::watch::channel(CollectorStatus::default());
    let (news_tx, mut news_rx) = tokio::sync::watch::channel(collector::News::default());
    match app.second_connection() {
        Ok(db) => {
            tokio::spawn(collector::run_global(db.clone(), catalog.clone(), app.control.subscribe(), wanted, news_tx));
            tokio::spawn(collector::run(db, catalog, app.patches(), app.control.subscribe(), status_tx));
        }
        Err(e) => app.set_boot_error(format!("No pude abrir la base local: {e}")),
    }
    let (tx, mut rx) = tokio::sync::mpsc::channel(32);
    tokio::spawn(lcu::watch(app.lol_dir.clone(), tx));
    let (mut collecting, mut listening, mut seen) = (true, true, 0);
    loop {
        tokio::select! {
            Some(u) = rx.recv() => {
                on_update(&app, u).await;
                app.refresh(false).await;
            }
            r = status_rx.changed(), if collecting => {
                if r.is_err() { collecting = false; continue; }
                let status = status_rx.borrow_and_update().clone();
                let reload = app.set_status(status);
                app.refresh(reload).await;
            }
            r = news_rx.changed(), if listening => {
                if r.is_err() { listening = false; continue; }
                let n = news_rx.borrow_and_update().clone();
                app.set_news(&n);
                let fresh = std::mem::replace(&mut seen, n.revision) != n.revision;
                app.refresh(fresh).await;
                if fresh {
                    // Las fichas abiertas se piden aparte: que se recarguen.
                    let _ = app.handle.emit("global", ());
                }
            }
        }
    }
}

async fn on_update(app: &App, u: Update) {
    match u {
        Update::Connected(client) => {
            let mastery = client.mastery().await.unwrap_or_default();
            app.set_client(Some(client), mastery);
            app.set_draft(Draft { phase: Phase::Idle, ..Default::default() });
        }
        Update::Disconnected => {
            app.set_client(None, vec![]);
            app.set_draft(Draft::default());
        }
        Update::Draft(d) => {
            if app.needs_pickable() {
                if let Some(c) = app.client() {
                    // Vacío significa "aún no se sabe", no "ninguno".
                    app.set_pickable(c.pickable().await.unwrap_or_default());
                }
            }
            app.set_draft(d);
        }
        Update::Idle => app.set_draft(Draft { phase: Phase::Idle, ..Default::default() }),
        Update::InGame => app.set_draft(Draft { phase: Phase::InGame, ..Default::default() }),
        Update::Finished(g) => app.finished(g),
    }
}
