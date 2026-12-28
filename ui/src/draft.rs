use crate::{api::call, buildbar::BuildBar, ctx, icons::{icon, role_icon, Icon}, parts::*, View};
use leptos::prelude::*;
use model::*;
use serde_json::json;
use std::time::Duration;
use wasm_bindgen_futures::spawn_local;

#[component]
pub fn Draft() -> impl IntoView {
    let c = ctx();
    // Campeón cuya build se está mirando sin haberlo elegido.
    let preview = RwSignal::new(None::<ChampionId>);
    let preview_builds = RwSignal::new(Vec::<Build>::new());
    let mine = Memo::new(move |_| c.snap.read().draft.me().and_then(|m| m.champion));
    let role = Memo::new(move |_| c.snap.read().role);
    let phase = Memo::new(move |_| c.snap.read().draft.phase);
    let picks = Memo::new(move |_| c.snap.read().picks.clone());
    let bans = Memo::new(move |_| c.snap.read().bans.clone());

    // Marcar o fijar campeón manda sobre lo que se estuviera mirando.
    Effect::new(move |_| { mine.get(); preview.set(None); });
    Effect::new(move |_| {
        c.fresh.track();
        let (Some(id), Some(role)) = (preview.get(), role.get()) else { preview_builds.set(vec![]); return };
        spawn_local(async move {
            if let Ok(d) = call::<ChampionDetail>("champion", json!({"id": id, "role": role})).await {
                if preview.get_untracked() == Some(id) {
                    preview_builds.set(d.builds);
                }
            }
        });
    });
    let shown = Memo::new(move |_| preview.get().or(mine.get()));
    Effect::new(move |_| if let Some(id) = shown.get().or_else(|| picks.with(|p| p.first().map(|s| s.champion))) { c.hero.set(Some(id)) });
    let builds = Memo::new(move |_| if preview.get().is_some() { preview_builds.get() } else { c.snap.read().builds.clone() });

    // Teclas 1 a 5: mirar esa sugerencia.
    let keys = window_event_listener(leptos::ev::keydown, move |e| {
        if e.alt_key() || e.ctrl_key() || e.meta_key() { return; }
        if let Some(s) = e.key().parse::<usize>().ok().and_then(|n| picks.get_untracked().get(n.wrapping_sub(1)).cloned()) {
            preview.update(|p| *p = if *p == Some(s.champion) { None } else { Some(s.champion) });
        }
    });
    on_cleanup(move || keys.remove());

    let selecting = move || matches!(phase.get(), Phase::Planning | Phase::Ban | Phase::Pick | Phase::Finalization);
    view! {
        <main class="draft">
            <PhaseLine/>
            <div class="board" class:solo=move || !selecting()>
                {move || selecting().then(|| view! { <Team ally=true/> })}
                <section class="center" aria-label="Sugerencias">
                    {move || {
                        let s = c.snap.read();
                        if selecting() && !s.draft.supported {
                            return view! { <p class="empty">"Este modo no usa draft en la Grieta. Las sugerencias vuelven en tu próxima clasificatoria o normal con draft."</p> }.into_any();
                        }
                        match phase.get() {
                            Phase::Offline => view! { <Welcome/> }.into_any(),
                            Phase::InGame => view! { <p class="empty">"Buena partida. La descarga de datos está en pausa y el resultado se guardará en Historial al terminar."</p> }.into_any(),
                            _ => ().into_any(),
                        }
                    }}
                    {move || {
                        let list = bans.get();
                        (phase.get() == Phase::Ban || phase.get() == Phase::Planning || phase.get() == Phase::Idle).then_some(list).filter(|l| !l.is_empty()).map(|l| view! {
                            <h2>"Bans que más te ayudan"</h2>
                            <ol class="bans-list glass">{l.into_iter().map(|s| view! {
                                <li>{portrait(s.champion, "face")}<div><b>{c.champion(s.champion).name}</b>
                                    {s.reasons.into_iter().map(|r| view! { <span class="dim">{r.text}</span> }).collect_view()}</div></li>
                            }).collect_view()}</ol>
                        })
                    }}
                    {move || {
                        let l = picks.get();
                        (!l.is_empty()).then(|| view! {
                            <h2>{move || if phase.get() == Phase::Idle { "Buenas opciones para empezar" } else { "Opciones para ti" }}</h2>
                            <ol class="picks">{l.into_iter().map(|s| view! { <Pick s preview/> }).collect_view()}</ol>
                        })
                    }}
                    {move || {
                        let need = c.snap.with(|s| s.picks.is_empty() && (s.draft.phase == Phase::Idle || (s.draft.supported && selecting())) && s.draft.locked_champion().is_none());
                        need.then(|| view! {
                            <div class="empty">
                                <p>{move || if role.get().is_none() { "Elige tu rol para ver opciones." } else { "Todavía no hay datos. Elige tus campeones para empezar con tu experiencia." }}</p>
                                <button class="primary" on:click=move |_| c.view.set(View::Settings)>"Ir a Ajustes"</button>
                            </div>
                        })
                    }}
                    {move || c.snap.read().mine.clone().filter(|_| c.snap.read().draft.locked_champion().is_some()).map(|s| view! {
                        <h2>"Tu elección en este draft"</h2>
                        <ol class="picks"><Pick s preview/></ol>
                    })}
                </section>
                {move || selecting().then(|| view! { <Team ally=false/> })}
            </div>
            {move || shown.get().map(|id| view! { <BuildBar champion=id builds preview/> })}
        </main>
    }
}

#[component]
fn Welcome() -> impl IntoView {
    let c = ctx();
    view! {
        <div class="welcome glass">
            <h1>"Abre League of Legends"</h1>
            <p>"La app se conecta sola y te acompaña desde los bans hasta exportar tu build."</p>
            <ul class="steps">
                <li class:done=move || !c.settings.read().pool.is_empty()>{icon(Icon::Users)}"Elige tu rol y tus campeones habituales"</li>
                <li class:done=move || c.has_key.get()>{icon(Icon::Key)}"Opcional: pega tu clave de Riot para sumar partidas de LAN y LAS"</li>
            </ul>
            <button class="primary" on:click=move |_| c.view.set(View::Settings)>"Ir a Ajustes"</button>
        </div>
    }
}

#[component]
fn PhaseLine() -> impl IntoView {
    let c = ctx();
    let end = RwSignal::new(0.0f64);
    let now = RwSignal::new(js_sys::Date::now());
    let left = Memo::new(move |_| c.snap.with(|s| (s.draft.phase, s.draft.my_turn, s.draft.time_left_ms)));
    Effect::new(move |_| end.set(js_sys::Date::now() + left.get().2 as f64));
    if let Ok(h) = set_interval_with_handle(move || now.set(js_sys::Date::now()), Duration::from_millis(500)) {
        on_cleanup(move || h.clear());
    }
    let title = move || match (left.get().0, left.get().1) {
        (Phase::Planning, _) => "Muestra lo que quieres jugar",
        (Phase::Ban, true) => "Te toca banear",
        (Phase::Ban, false) => "Bans en curso",
        (Phase::Pick, true) => "Te toca elegir",
        (Phase::Pick, false) => "Esperando picks",
        (Phase::Finalization, _) => "Exporta tu build antes de empezar",
        (Phase::Idle, _) => "Listo para la próxima selección",
        (Phase::InGame, _) => "En partida",
        (Phase::Offline, _) => "",
    };
    let seconds = move || {
        let s = ((end.get() - now.get()) / 1000.0).ceil();
        (s > 0.0 && s < 600.0).then_some(s as u32)
    };
    view! {
        {move || (left.get().0 != Phase::Offline).then(|| view! {
            <div class="phase" class:turn=move || left.get().1>
                <h1>{title}</h1>
                {move || seconds().map(|s| view! { <span class="clock">{s}" s"</span> })}
                <div class="bans" aria-label="Campeones baneados">{move || c.snap.read().draft.bans.iter().map(|b| portrait(*b, "banned")).collect_view()}</div>
                {role_picker(move || c.snap.read().role, move |r| spawn_local(async move { let _ = call::<()>("set_role", json!({"role": r})).await; }))}
            </div>
        })}
    }
}

#[component]
fn Team(ally: bool) -> impl IntoView {
    let c = ctx();
    let slots = Memo::new(move |_| c.snap.with(|s| if ally { s.draft.allies.clone() } else { s.draft.enemies.clone() }));
    view! {
        <aside class="team glass" class:foe=!ally aria-label=if ally { "Tu equipo" } else { "Rivales" }>
            <h2>{if ally { "Tu equipo" } else { "Rivales" }}</h2>
            <ul>{move || slots.get().into_iter().map(|s| {
                let role = s.role.map(Role::label).unwrap_or("");
                let (face, name, state) = match s.champion {
                    Some(id) => (portrait(id, "face"), c.champion(id).name, if s.locked { role.to_string() } else { format!("{role} (sin fijar)") }),
                    None => (view! { <span class="face blank">{s.role.map(role_icon)}</span> }.into_any(), if s.is_me { "Tú".into() } else { "Por elegir".into() }, role.to_string()),
                };
                view! { <li class:me=s.is_me class:open=!s.locked>{face}<div><b>{name}</b><span class="dim">{state}</span></div></li> }
            }).collect_view()}</ul>
        </aside>
    }
}

#[component]
fn Pick(s: Suggestion, preview: RwSignal<Option<ChampionId>>) -> impl IntoView {
    let c = ctx();
    let id = s.champion;
    let champ = c.champion(id);
    let bar = balance(&s.reasons);
    view! {
        <li>
            <button class="pick glass" aria-pressed=move || (preview.get() == Some(id)).to_string()
                on:click=move |_| preview.update(|p| *p = if *p == Some(id) { None } else { Some(id) })>
                {portrait(id, "face big")}
                <span class="who"><b>{champ.name}</b><span class="dim">{confidence(s.confidence, s.games)}</span>
                    {s.in_pool.then(|| view! { <span class="pool">"De tu grupo"</span> })}</span>
                <span class="why">{bar}
                    <span class="reasons">{s.reasons.into_iter().take(3).map(|r| view! {
                        <span class:good={r.points > 0.0} class:bad={r.points < 0.0}>{icon(if r.points < 0.0 { Icon::Down } else { Icon::Up })}{r.text}</span>
                    }).collect_view()}</span>
                </span>
            </button>
        </li>
    }
}
