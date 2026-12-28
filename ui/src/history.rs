use crate::{api::{call, listen}, ctx, parts::*};
use leptos::prelude::*;
use model::*;
use serde_json::json;
use wasm_bindgen::JsValue;
use wasm_bindgen_futures::spawn_local;

#[component]
pub fn History() -> impl IntoView {
    let c = ctx();
    let games = RwSignal::new(None::<Vec<PlayedGame>>);
    let load = move || spawn_local(async move {
        match call::<Vec<PlayedGame>>("history", json!({})).await {
            Ok(v) => { games.try_set(Some(v)); }
            Err(e) => c.say(false, e),
        }
    });
    load();
    listen("history", move |_: Option<()>| if !games.is_disposed() { load() });
    let note = move |id: u64, text: String| spawn_local(async move {
        match call::<()>("set_note", json!({"id": id, "note": text})).await {
            Ok(()) => c.say(true, "Nota guardada"),
            Err(e) => c.say(false, e),
        }
    });
    let date = |at: i64| {
        let d = js_sys::Date::new(&JsValue::from_f64(at as f64 * 1000.0));
        String::from(d.to_locale_date_string("es-419", &js_sys::Object::new()))
    };
    view! {
        <main class="page">
            <h1>"Historial"</h1>
            {move || games.get().map(|l| if l.is_empty() {
                view! { <p class="empty">"Tus partidas en la Grieta se guardan aquí cuando terminan, si la app está abierta."</p> }.into_any()
            } else {
                let wins = l.iter().filter(|g| g.win).count();
                view! {
                    <p class="dim">{format!("{wins} ganadas de {}. Solo se guarda en tu PC.", l.len())}</p>
                    <ul class="games glass">{l.into_iter().map(|g| view! {
                        <li class:won=g.win>{portrait(g.champion, "face")}
                            <div><b>{c.champion(g.champion).name}</b><span class="dim">{format!("{} {}", g.role.map(Role::label).unwrap_or(""), date(g.at))}</span></div>
                            <span class="result">{if g.win { "Victoria" } else { "Derrota" }}</span>
                            <input maxlength="500" placeholder="¿Qué aprendiste?" aria-label="Nota" prop:value=g.note on:change=move |e| note(g.id, event_target_value(&e))/>
                        </li>
                    }).collect_view()}</ul>
                }.into_any()
            })}
        </main>
    }
}
