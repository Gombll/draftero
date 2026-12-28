use crate::{api::call, champions::plain, ctx, icons::{icon, Icon}, parts::*};
use leptos::prelude::*;
use serde_json::json;
use wasm_bindgen_futures::spawn_local;

#[component]
pub fn Preferences() -> impl IntoView {
    let c = ctx();
    let query = RwSignal::new(String::new());
    let key = RwSignal::new(String::new());
    let found = Memo::new(move |_| {
        let q = plain(&query.read());
        let pool = c.settings.read().pool.clone();
        let mut v: Vec<_> = c.catalog.read().champions.values().filter(|x| !pool.contains(&x.id) && !q.is_empty() && plain(&x.name).contains(&q)).map(|x| (x.name.clone(), x.id)).collect();
        v.sort();
        v.truncate(10);
        v
    });
    let save_key = move |_| {
        let k = key.get_untracked();
        spawn_local(async move {
            match call::<()>("set_key", json!({"key": k})).await {
                Ok(()) => { key.set(String::new()); c.has_key.set(true); c.say(true, "Clave guardada en Windows"); }
                Err(e) => c.say(false, e),
            }
        });
    };
    let drop_key = move |_| spawn_local(async move {
        match call::<()>("clear_key", json!({})).await {
            Ok(()) => { c.has_key.set(false); c.say(true, "Clave borrada"); }
            Err(e) => c.say(false, e),
        }
    });
    let check = move |label: &'static str, get: fn(&model::Settings) -> bool, set: fn(&mut model::Settings, bool)| view! {
        <label class="check"><input type="checkbox" prop:checked=move || get(&c.settings.read()) on:change=move |e| { let v = event_target_checked(&e); c.save_settings(move |s| set(s, v)) }/>{label}</label>
    };
    let platform = move |code: &'static str, label: &'static str| view! {
        <label class="check"><input type="checkbox" prop:checked=move || c.settings.read().platforms.iter().any(|p| p == code)
            on:change=move |e| { let on = event_target_checked(&e); c.save_settings(move |s| { s.platforms.retain(|p| p != code); if on { s.platforms.push(code.into()) } }) }/>{label}</label>
    };
    view! {
        <main class="page settings">
            <h1>"Ajustes"</h1>
            <section class="glass">
                <h2>"Cómo juegas"</h2>
                {role_picker(move || c.settings.read().role, move |r| c.save_settings(move |s| s.role = Some(r)))}
                <div class="pool-list">{move || c.settings.get().pool.into_iter().map(|id| view! {
                    <button class="cell" title="Quitar" on:click=move |_| c.save_settings(move |s| s.pool.retain(|p| *p != id))>{portrait(id, "face")}<span>{c.champion(id).name}</span></button>
                }).collect_view()}</div>
                <label class="search">{icon(Icon::Search)}<input type="search" placeholder="Añadir campeón a tu grupo" aria-label="Añadir campeón a tu grupo" bind:value=query/></label>
                <div class="pool-list">{move || found.get().into_iter().map(|(n, id)| view! {
                    <button class="cell" on:click=move |_| { c.save_settings(move |s| s.pool.push(id)); query.set(String::new()) }>{portrait(id, "face")}<span>{n}</span></button>
                }).collect_view()}</div>
                {check("Sugerir solo campeones de mi grupo", |s| s.only_pool, |s, v| s.only_pool = v)}
                {check("Llevo Destello en la F", |s| s.flash_on_f, |s, v| s.flash_on_f = v)}
            </section>
            <section class="glass">
                <h2>"Datos de OP.GG"</h2>
                <p>"Estadísticas públicas de todas las regiones, para tener sugerencias y builds sin clave. Solo se envía el campeón y el rol que se consulta, nunca tu cuenta."</p>
                {check("Usar estadísticas de OP.GG", |s| s.global, |s, v| s.global = v)}
                <p class="dim">{move || { let g = c.snap.read().global.clone(); match g.error {
                    Some(e) if c.settings.read().global => format!("{e}. Se reintentará solo."),
                    _ if !c.settings.read().global => String::new(),
                    _ if g.seats == 0 => "Descargando la primera lista…".into(),
                    _ => format!("{} campeones por rol, {} con rivales y build.", g.seats, g.detailed),
                }}}</p>
            </section>
            <section class="glass">
                <h2>"Partidas de LAN y LAS"</h2>
                <p>"Descarga clasificatorias desde la API oficial de Riot y las guarda en tu PC. Ajustan los datos de OP.GG a tu región; sin OP.GG hacen falta unas 5000 para que sean fiables."</p>
                {move || if c.has_key.get() { view! {
                    <p>"Hay una clave guardada en el Administrador de credenciales de Windows. "<button class="quiet" on:click=drop_key>"Borrar clave"</button></p> }.into_any()
                } else { ().into_any() }}
                <div class="inline"><input type="password" autocomplete="off" placeholder="RGAPI-…" aria-label="Clave de Riot" bind:value=key/>
                    <button class="primary" disabled=move || key.read().trim().is_empty() on:click=save_key>"Guardar clave"</button></div>
                <p class="dim">"Pídela en developer.riotgames.com como Personal API Key. La clave de desarrollo también sirve, pero caduca cada 24 horas."</p>
                {check("Descargar partidas en segundo plano", |s| s.collect, |s, v| s.collect = v)}
                {platform("LA1", "Latinoamérica Norte (LAN)")}
                {platform("LA2", "Latinoamérica Sur (LAS)")}
            </section>
            <section class="glass">
                <h2>"Conexión con LoL"</h2>
                <label class="stack">"Carpeta de League of Legends, solo si no se detecta sola"
                    <input placeholder="D:\\Riot Games\\League of Legends" prop:value=move || c.settings.read().lol_dir.clone()
                        on:change=move |e| { let v = event_target_value(&e); c.save_settings(move |s| s.lol_dir = v) }/></label>
            </section>
            <section class="glass">
                <h2>"Atajos"</h2>
                <p><kbd>"1"</kbd>" a "<kbd>"5"</kbd>" mirar una sugerencia. "<kbd>"Ctrl+E"</kbd>" exportar todo. "<kbd>"Alt+1"</kbd>" a "<kbd>"Alt+5"</kbd>" cambiar de sección."</p>
            </section>
            <p class="legal">"Draftero isn't endorsed by Riot Games and doesn't reflect the views or opinions of Riot Games or anyone officially involved in producing or managing Riot Games properties. Riot Games, and all associated properties are trademarks or registered trademarks of Riot Games, Inc."</p>
        </main>
    }
}
