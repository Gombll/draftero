mod api;
mod buildbar;
mod champions;
mod draft;
mod editor;
mod history;
mod icons;
mod parts;
mod settings;

use api::{call, listening};
use icons::{icon, Icon};
use leptos::prelude::*;
use model::*;
use serde::Deserialize;
use serde_json::json;
use std::sync::Arc;
use wasm_bindgen_futures::spawn_local;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum View {
    Draft,
    Champions,
    Builds,
    History,
    Settings,
}

const VIEWS: [(View, &str, Icon); 5] = [
    (View::Draft, "Partida", Icon::Swords), (View::Champions, "Campeones", Icon::Users), (View::Builds, "Mis builds", Icon::Layers),
    (View::History, "Historial", Icon::History), (View::Settings, "Ajustes", Icon::Settings),
];

/// Estado global; todo son señales, así que se copia sin coste.
#[derive(Clone, Copy)]
pub struct Ctx {
    pub catalog: RwSignal<Arc<Catalog>>,
    pub snap: RwSignal<Snapshot>,
    /// Cuántos avisos de estado han llegado.
    pub snaps: StoredValue<u32>,
    pub settings: RwSignal<Settings>,
    pub has_key: RwSignal<bool>,
    pub error: RwSignal<Option<String>>,
    pub view: RwSignal<View>,
    pub compact: RwSignal<bool>,
    /// Campeón abierto en la vista Campeones.
    pub open: RwSignal<Option<ChampionId>>,
    /// Build abierta en el editor.
    pub editing: RwSignal<Option<Build>>,
    pub notice: RwSignal<Vec<(bool, String)>>,
    /// Campeón cuya ilustración tiñe la ventana.
    pub hero: RwSignal<Option<ChampionId>>,
    /// Cambia cuando llegan datos nuevos de OP.GG.
    pub fresh: RwSignal<u32>,
}

impl Ctx {
    pub fn champion(&self, id: ChampionId) -> Champion {
        self.catalog.read_untracked().champions.get(&id).cloned().unwrap_or(Champion { id, name: "Desconocido".into(), ..Default::default() })
    }

    pub fn say(&self, ok: bool, text: impl Into<String>) {
        self.show(vec![(ok, text.into())]);
    }

    pub fn show(&self, lines: Vec<(bool, String)>) {
        // Los fallos se quedan hasta cerrarlos; los aciertos se van solos.
        let keep = lines.iter().any(|l| !l.0);
        self.notice.set(lines.clone());
        let notice = self.notice;
        if !keep {
            set_timeout(move || if notice.get_untracked() == lines { notice.set(vec![]) }, std::time::Duration::from_secs(4));
        }
    }

    pub fn export(&self, build: Build, parts: Vec<ExportPart>) {
        let ctx = *self;
        spawn_local(async move {
            match call::<Vec<ExportResult>>("export", json!({"build": build, "parts": parts})).await {
                Ok(r) => ctx.show(r.into_iter().map(|x| (x.ok, x.message)).collect()),
                Err(e) => ctx.say(false, e),
            }
        });
    }

    pub fn save_settings(&self, change: impl FnOnce(&mut Settings)) {
        let ctx = *self;
        ctx.settings.update(change);
        let s = ctx.settings.get_untracked();
        spawn_local(async move {
            if let Err(e) = call::<()>("save_settings", json!({"settings": s})).await {
                ctx.say(false, format!("No se guardó: {e}"));
            }
        });
    }
}

pub fn ctx() -> Ctx {
    expect_context()
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Boot {
    catalog: Option<Catalog>,
    error: Option<String>,
    settings: Settings,
    has_key: bool,
}

fn load(ctx: Ctx) {
    spawn_local(async move {
        match call::<Boot>("boot", json!({})).await {
            Ok(b) => {
                ctx.settings.set(b.settings);
                ctx.has_key.set(b.has_key);
                ctx.error.set(b.error);
                if let Some(c) = b.catalog {
                    ctx.catalog.set(Arc::new(c));
                }
            }
            Err(e) => ctx.error.set(Some(e)),
        }
        let before = ctx.snaps.get_value();
        if let Ok(s) = call::<Snapshot>("snapshot", json!({})).await {
            // Un aviso llegado entretanto es más nuevo que esta respuesta.
            if ctx.snaps.get_value() == before { ctx.snap.set(s); }
        }
    });
}

fn main() {
    console_error_panic_hook::set_once();
    leptos::mount::mount_to_body(Shell);
}

#[component]
fn Shell() -> impl IntoView {
    let ctx = Ctx {
        catalog: RwSignal::new(Arc::default()), snap: RwSignal::default(), snaps: StoredValue::new(0), settings: RwSignal::default(), has_key: RwSignal::new(false),
        error: RwSignal::new(None), view: RwSignal::new(View::Draft), compact: RwSignal::new(false), open: RwSignal::new(None),
        editing: RwSignal::new(None), notice: RwSignal::default(), fresh: RwSignal::new(0), hero: RwSignal::new(None),
    };
    provide_context(ctx);
    // Primero escuchar y luego pedir el estado: al revés se pierde lo que
    // cambie en medio, y la app parecería desconectada.
    spawn_local(async move {
        listening("boot", move |_: Option<()>| load(ctx)).await;
        listening("global", move |_: Option<()>| ctx.fresh.update(|n| *n += 1)).await;
        listening("snapshot", move |s: Snapshot| { ctx.snaps.update_value(|n| *n += 1); ctx.snap.set(s); }).await;
        load(ctx);
    });

    // Alt+1..5 cambia de vista.
    let _ = window_event_listener(leptos::ev::keydown, move |e| {
        if e.alt_key() {
            if let Some(v) = e.key().parse::<usize>().ok().and_then(|n| VIEWS.get(n.wrapping_sub(1))) {
                e.prevent_default();
                ctx.view.set(v.0);
            }
        }
    });
    let toggle = move |_| {
        ctx.compact.update(|c| *c = !*c);
        let on = ctx.compact.get_untracked();
        if on {
            ctx.view.set(View::Draft);
        }
        spawn_local(async move { let _ = call::<()>("set_compact", json!({"on": on})).await; });
    };
    let ready = Memo::new(move |_| !ctx.catalog.read().champions.is_empty());

    view! {
        <parts::Backdrop/>
        <div class="shell" class:compact=move || ctx.compact.get()>
            <header class="top">
                <nav class="glass lens slide" aria-label="Secciones">
                    {VIEWS.into_iter().enumerate().map(|(i, (v, name, glyph))| view! {
                        <button class="tab" aria-current=move || (ctx.view.get() == v).then_some("page") title=format!("Alt+{}", i + 1)
                            on:click=move |_| ctx.view.set(v)>{icon(glyph)}<span>{name}</span></button>
                    }).collect_view()}
                </nav>
                <parts::Status/>
                <button class="glass round" aria-pressed=move || ctx.compact.get().to_string() on:click=toggle
                    title=move || if ctx.compact.get() { "Ampliar" } else { "Modo compacto" } aria-label="Modo compacto">
                    {move || icon(if ctx.compact.get() { Icon::Grow } else { Icon::Shrink })}
                </button>
            </header>
            {move || ctx.error.get().map(|e| view! { <p class="alert" role="alert">{e}</p> })}
            <Show when=move || ready.get() fallback=move || view! {
                <main class="page"><p class="empty">{move || if ctx.error.get().is_none() { "Preparando los datos del parche…" } else { "" }}</p></main>
            }>
                {move || match ctx.view.get() {
                    View::Draft => view! { <draft::Draft/> }.into_any(),
                    View::Champions => view! { <champions::Champions/> }.into_any(),
                    View::Builds => view! { <editor::MyBuilds/> }.into_any(),
                    View::History => view! { <history::History/> }.into_any(),
                    View::Settings => view! { <settings::Preferences/> }.into_any(),
                }}
            </Show>
            <parts::Notice/>
        </div>
    }
}
