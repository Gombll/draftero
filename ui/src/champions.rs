use crate::{api::call, buildbar::BuildBar, ctx, icons::{icon, Icon}, parts::*};
use leptos::prelude::*;
use model::*;
use serde_json::json;
use wasm_bindgen_futures::spawn_local;

/// Sin tildes ni signos: "kaisa" encuentra "Kai'Sa".
pub fn plain(s: &str) -> String {
    s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).map(|c| match c {
        'á' => 'a', 'é' => 'e', 'í' => 'i', 'ó' => 'o', 'ú' | 'ü' => 'u', 'ñ' => 'n', c => c,
    }).collect()
}

#[component]
pub fn Champions() -> impl IntoView {
    let c = ctx();
    let query = RwSignal::new(String::new());
    let role = RwSignal::new(c.snap.get_untracked().role.or(c.settings.get_untracked().role).unwrap_or(Role::Middle));
    let detail = RwSignal::new(None::<ChampionDetail>);
    let builds = Memo::new(move |_| detail.get().map(|d| d.builds).unwrap_or_default());
    let preview = RwSignal::new(None);
    Effect::new(move |before: Option<(Option<ChampionId>, Role)>| {
        let (id, r) = (c.open.get(), role.get());
        c.fresh.track();
        if id.is_some() { c.hero.set(id); }
        // Si solo llegaron datos nuevos se actualiza sin vaciar la ficha.
        if before != Some((id, r)) { detail.set(None); }
        let Some(id) = id else { return (None, r) };
        spawn_local(async move {
            match call::<ChampionDetail>("champion", json!({"id": id, "role": r})).await {
                Ok(d) if c.open.get_untracked() == Some(id) && role.get_untracked() == r => detail.set(Some(d)),
                Ok(_) => {}
                Err(e) => c.say(false, e),
            }
        });
        (Some(id), r)
    });
    let list = Memo::new(move |_| {
        let q = plain(&query.read());
        let mut v: Vec<_> = c.catalog.read().champions.values().filter(|x| plain(&x.name).contains(&q)).map(|x| (x.name.clone(), x.id)).collect();
        v.sort();
        v
    });
    let side = move |title: &'static str, l: Vec<Matchup>| view! {
        <div><h2>{title}</h2>
            {if l.is_empty() { view! { <p class="dim">"Faltan partidas para saberlo."</p> }.into_any() } else { view! {
                <ul class="matchups">{l.into_iter().map(|m| view! {
                    <li>{portrait(m.champion, "face")}<b>{c.champion(m.champion).name}</b><span class="num">{format!("{:+.1}", m.points)}</span><span class="dim">{games(m.games)}</span></li>
                }).collect_view()}</ul> }.into_any() }}
        </div>
    };
    view! {
        <main class="page champions">
            <section class="browse glass">
                <label class="search">{icon(Icon::Search)}<input type="search" placeholder="Buscar campeón" aria-label="Buscar campeón" bind:value=query/></label>
                <div class="grid">{move || list.get().into_iter().map(|(name, id)| view! {
                    <button class="cell" aria-pressed=move || (c.open.get() == Some(id)).to_string() on:click=move |_| c.open.set(Some(id))>{portrait(id, "face")}<span>{name}</span></button>
                }).collect_view()}</div>
                {move || list.read().is_empty().then(|| view! { <p class="empty">"Ningún campeón se llama así."</p> })}
            </section>
            <section class="detail glass"><div class="scroll">
                {role_picker(move || Some(role.get()), move |r| role.set(r))}
                {move || c.open.get().is_none().then(|| view! { <p class="empty">"Elige un campeón para ver sus builds y sus rivales de línea."</p> })}
                {move || c.open.get().zip(detail.get()).map(|(id, d)| view! {
                    <h1>{c.champion(id).name}</h1>
                    <p class="dim">{if d.games == 0 { "Sin partidas en este rol.".to_string() } else { format!("{:.1} % de victorias corregido por muestra, {}", d.win_rate, games(d.games)) }}</p>
                    <div class="two">{side("Le va bien contra", d.good)}{side("Sufre contra", d.bad)}</div>
                    <BuildBar champion=id builds preview/>
                })}
            </div></section>
        </main>
    }
}
