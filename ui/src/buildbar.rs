use crate::{ctx, icons::{icon, Icon}, parts::*, View};
use leptos::prelude::*;
use model::*;

/// Resume el orden de habilidades: arranque y prioridad.
fn skill_text(s: &[u8]) -> Option<String> {
    if s.len() < 6 { return None; }
    let key = |k: &u8| ["Q", "W", "E", "R"][(*k as usize).clamp(1, 4) - 1];
    let start = s.iter().take(3).map(key).collect::<Vec<_>>().join(", ");
    let mut order = vec![1u8, 2, 3];
    let count = |k: u8| s.iter().take(13).filter(|x| **x == k).count();
    order.sort_by_key(|k| std::cmp::Reverse(count(*k)));
    Some(format!("Empieza {start}. Sube {}", order.iter().map(key).collect::<Vec<_>>().join(", ")))
}

pub fn build_body(b: &Build) -> impl IntoView {
    let r = &b.runes;
    let row = |title: &'static str, ids: Vec<u32>| (!ids.is_empty()).then(|| view! {
        <div class="group"><h3>{title}</h3><div class="icons">{ids.into_iter().map(item).collect_view()}</div></div>
    });
    view! {
        <div class="build">
            <div class="group"><h3>"Runas"</h3><div class="icons">
                {r.perks.iter().enumerate().map(|(i, p)| rune(*p, match i { 0 => "rune key", 4 => "rune gap", 6 => "rune small gap", 7.. => "rune small", _ => "rune" })).collect_view()}
            </div></div>
            <div class="group"><h3>"Hechizos"</h3><div class="icons">{b.spells.into_iter().filter(|s| *s != 0).map(spell).collect_view()}</div></div>
            {row("Inicio", b.starter.clone())}
            {row("Núcleo, en orden", b.core.clone())}
            {row("Botas", b.boots.into_iter().collect())}
            {row("Según la partida", b.situational.clone())}
            {skill_text(&b.skills).map(|t| view! { <div class="group"><h3>"Habilidades"</h3><p>{t}</p></div> })}
        </div>
    }
}

#[component]
pub fn BuildBar(champion: ChampionId, #[prop(into)] builds: Signal<Vec<Build>>, preview: RwSignal<Option<ChampionId>>) -> impl IntoView {
    let c = ctx();
    let index = RwSignal::new(0usize);
    let current = Memo::new(move |_| {
        let b = builds.get();
        b.get(index.get()).or(b.first()).cloned()
    });
    let everything = move || if let Some(b) = current.get_untracked() {
        c.export(b, vec![ExportPart::Runes, ExportPart::Items, ExportPart::Spells]);
    };
    let keys = window_event_listener(leptos::ev::keydown, move |e| {
        if e.ctrl_key() && e.key().eq_ignore_ascii_case("e") {
            e.prevent_default();
            everything();
        }
    });
    on_cleanup(move || keys.remove());
    let edit = move |b: Build| { c.editing.set(Some(b)); c.view.set(View::Builds); };
    let one = move |p: ExportPart| if let Some(b) = current.get_untracked() { c.export(b, vec![p]) };

    view! {
        <section class="buildbar glass lens" aria-label="Build">
            <div class="bar-head">
                {portrait(champion, "face")}
                <h2>{c.champion(champion).name}</h2>
                <div class="variants slide" role="group" aria-label="Variantes">
                    {move || builds.get().into_iter().enumerate().map(|(i, b)| view! {
                        <button aria-pressed=move || (index.get().min(builds.read().len().saturating_sub(1)) == i).to_string() on:click=move |_| index.set(i)>
                            {b.title.clone()}{(b.games > 0).then(|| view! { <span class="dim">{format!(" {} de {} ganadas", b.wins, b.games)}</span> })}
                        </button>
                    }).collect_view()}
                </div>
                {move || preview.get().is_some().then(|| view! { <button class="quiet" on:click=move |_| preview.set(None)>{icon(Icon::Hide)}"Dejar de mirar"</button> })}
                {move || current.get().map(|b| {
                    let own = b.kind == BuildKind::Custom;
                    view! {
                        <button class="quiet" on:click=move |_| edit(Build { id: if own { b.id } else { None }, ..b.clone() })>{icon(if own { Icon::Edit } else { Icon::Copy })}{if own { "Editar" } else { "Editar una copia" }}</button>
                    }
                })}
            </div>
            {move || match current.get() {
                Some(b) => view! {
                    <div class="bar-body">
                        {build_body(&b)}
                        <div class="export">
                            <button class="primary" title="Ctrl+E" on:click=move |_| everything()>{icon(Icon::Export)}"Exportar todo"</button>
                            <div>
                                <button class="quiet" on:click=move |_| one(ExportPart::Runes)>{icon(Icon::Rune)}"Runas"</button>
                                <button class="quiet" on:click=move |_| one(ExportPart::Items)>{icon(Icon::Item)}"Objetos"</button>
                                <button class="quiet" on:click=move |_| one(ExportPart::Spells)>{icon(Icon::Spell)}"Hechizos"</button>
                            </div>
                        </div>
                    </div>
                }.into_any(),
                None => view! {
                    <div class="bar-body"><p class="dim">"Aún no hay partidas de este campeón en este rol."</p>
                        <button class="primary" on:click=move |_| edit(Build { champion, title: "Mi build".into(), role: c.snap.get_untracked().role, ..Default::default() })>"Crear mi build"</button>
                    </div>
                }.into_any(),
            }}
        </section>
    }
}
