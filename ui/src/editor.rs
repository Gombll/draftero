use crate::{api::call, buildbar::build_body, champions::plain, ctx, icons::{icon, Icon}, parts::*};
use leptos::prelude::*;
use model::*;
use serde_json::json;
use wasm_bindgen_futures::spawn_local;

#[component]
pub fn MyBuilds() -> impl IntoView {
    let c = ctx();
    let list = RwSignal::new(Vec::<Build>::new());
    let reload = move || spawn_local(async move {
        match call::<Vec<Build>>("my_builds", json!({})).await {
            Ok(v) => list.set(v),
            Err(e) => c.say(false, e),
        }
    });
    Effect::new(move |_| if c.editing.read().is_none() { reload() });
    let confirm = RwSignal::new(None::<i64>);
    let remove = move |id: i64| {
        // Segundo clic para confirmar: borrar no se puede deshacer.
        if confirm.get_untracked() != Some(id) { confirm.set(Some(id)); return; }
        spawn_local(async move {
            match call::<()>("delete_build", json!({"id": id})).await {
                Ok(()) => { c.say(true, "Build borrada"); reload(); }
                Err(e) => c.say(false, e),
            }
        });
    };
    view! {
        <main class="page">
            {move || match c.editing.get() {
                Some(b) => view! { <Editor start=b/> }.into_any(),
                None => view! {
                    <div class="head glass"><h1>"Mis builds"</h1>
                        <button class="primary" on:click=move |_| c.editing.set(Some(Build { title: "Mi build".into(), role: c.settings.get_untracked().role, ..Default::default() }))>{icon(Icon::Plus)}"Crear build"</button></div>
                    {move || list.read().is_empty().then(|| view! { <p class="empty">"Aquí aparecen las builds que crees o copies. Salen junto a las calculadas cuando juegas ese campeón."</p> })}
                    <ul class="mine">{move || list.get().into_iter().map(|b| {
                        let (id, edit, send) = (b.id.unwrap_or(0), b.clone(), b.clone());
                        view! {
                            <li class="glass">
                                <div class="bar-head">{portrait(b.champion, "face")}<h2>{b.title.clone()}</h2>
                                    <span class="dim">{format!("{} {}", c.champion(b.champion).name, b.role.map(Role::label).unwrap_or("").to_lowercase())}</span>
                                    <button class="quiet" on:click=move |_| c.editing.set(Some(edit.clone()))>{icon(Icon::Edit)}"Editar"</button>
                                    <button class="quiet" on:click=move |_| remove(id)>{icon(Icon::Trash)}{move || if confirm.get() == Some(id) { "Confirmar borrado" } else { "Borrar" }}</button>
                                    <button class="primary" on:click=move |_| c.export(send.clone(), vec![ExportPart::Runes, ExportPart::Items])>{icon(Icon::Export)}"Exportar runas y objetos"</button>
                                </div>
                                {build_body(&b)}
                            </li>
                        }
                    }).collect_view()}</ul>
                }.into_any(),
            }}
        </main>
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Slot { Starter, Core, Boots, Situational }
const SLOTS: [(Slot, &str); 4] = [(Slot::Starter, "Inicio"), (Slot::Core, "Núcleo, en orden"), (Slot::Boots, "Botas"), (Slot::Situational, "Según la partida")];

fn items_mut(b: &mut Build, s: Slot) -> Option<&mut Vec<u32>> {
    match s { Slot::Starter => Some(&mut b.starter), Slot::Core => Some(&mut b.core), Slot::Situational => Some(&mut b.situational), Slot::Boots => None }
}
fn items_of(b: &Build, s: Slot) -> Vec<u32> {
    match s { Slot::Starter => b.starter.clone(), Slot::Core => b.core.clone(), Slot::Situational => b.situational.clone(), Slot::Boots => b.boots.into_iter().collect() }
}

#[component]
fn Editor(start: Build) -> impl IntoView {
    let c = ctx();
    let mut start = start;
    // Posiciones fijas: 0-3 primarias, 4-5 secundarias, 6-8 fragmentos.
    start.runes.perks.resize(9, 0);
    let b = RwSignal::new(start);
    let target = RwSignal::new(Slot::Core);
    let query = RwSignal::new(String::new());
    let trees = c.catalog.get_untracked().trees.clone();
    let trees2 = trees.clone();

    let primary = move |id: u32| b.update(|b| {
        if b.runes.primary_style == id { return; }
        b.runes.primary_style = id;
        b.runes.perks[..4].fill(0);
        if b.runes.sub_style == id { b.runes.sub_style = 0; b.runes.perks[4..6].fill(0); }
    });
    let secondary = move |id: u32| b.update(|b| if b.runes.sub_style != id { b.runes.sub_style = id; b.runes.perks[4..6].fill(0); });
    // Dos secundarias de filas distintas: la nueva sustituye a la de su fila o a la más antigua.
    let pick_sub = move |tree: &RuneTree, row: usize, id: u32| {
        let row_ids: Vec<u32> = tree.slots[row].iter().map(|r| r.id).collect();
        b.update(|b| {
            let p = &mut b.runes.perks;
            if p[4] == id || p[5] == id { return; }
            if row_ids.contains(&p[4]) { p[4] = id }
            else if row_ids.contains(&p[5]) || p[5] == 0 { p[5] = id }
            else { p[4] = p[5]; p[5] = id }
        });
    };
    let found = Memo::new(move |_| {
        let (q, t) = (plain(&query.read()), target.get());
        let mut v: Vec<Item> = c.catalog.read().items.values().filter(|i| match t {
            Slot::Starter => i.kind == ItemKind::Starter,
            Slot::Boots => i.kind == ItemKind::Boots,
            _ => i.kind == ItemKind::Completed,
        } && plain(&i.name).contains(&q)).cloned().collect();
        v.sort_by(|a, b| a.name.cmp(&b.name));
        v
    });
    let add = move |id: u32| b.update(|b| match target.get_untracked() {
        Slot::Boots => b.boots = Some(id),
        s => if let Some(v) = items_mut(b, s) { if v.len() < 6 && (s == Slot::Starter || !v.contains(&id)) { v.push(id) } },
    });
    let missing = Memo::new(move |_| {
        let b = b.read();
        if b.champion == 0 { Some("Elige un campeón") }
        else if !b.runes.is_complete() { Some("Completa todas las runas") }
        else if b.spells.contains(&0) { Some("Elige dos hechizos") }
        else if b.title.trim().is_empty() { Some("Ponle nombre") }
        else { None }
    });
    let save = move |_| {
        let build = b.get_untracked();
        spawn_local(async move {
            match call::<i64>("save_build", json!({"build": build})).await {
                Ok(_) => { c.say(true, "Build guardada"); c.editing.set(None); }
                Err(e) => c.say(false, e),
            }
        });
    };
    let mut names: Vec<_> = c.catalog.get_untracked().champions.values().map(|x| (x.name.clone(), x.id)).collect();
    names.sort();
    let spells: Vec<u32> = c.catalog.get_untracked().spells.keys().copied().collect();

    view! {
        <div class="editor">
            <div class="head glass">
                <h1>{if b.get_untracked().id.is_some() { "Editar build" } else { "Nueva build" }}</h1>
                <span class="dim">{move || missing.get()}</span>
                <button class="quiet" on:click=move |_| c.editing.set(None)>"Descartar"</button>
                <button class="primary" disabled=move || missing.get().is_some() on:click=save>{icon(Icon::Check)}"Guardar build"</button>
            </div>
            <div class="fields glass">
                <label>"Campeón"<select on:change=move |e| b.update(|b| b.champion = event_target_value(&e).parse().unwrap_or(0))>
                    <option value="0">"Elegir"</option>
                    {names.into_iter().map(|(n, id)| view! { <option value=id.to_string() selected=b.get_untracked().champion == id>{n}</option> }).collect_view()}
                </select></label>
                <label>"Nombre"<input maxlength="40" prop:value=move || b.read().title.clone() on:input=move |e| b.update(|b| b.title = event_target_value(&e))/></label>
                <div class="field"><span>"Rol"</span>{role_picker(move || b.read().role, move |r| b.update(|b| b.role = Some(r)))}</div>
            </div>
            <div class="columns">
                <section class="glass">
                    <h2>"Runas principales"</h2>
                    <div class="trees">{trees.iter().map(|t| { let id = t.id; view! {
                        <button class="pickable" aria-pressed=move || (b.read().runes.primary_style == id).to_string() on:click=move |_| primary(id)>{rune_icon(&t.icon, &t.name, "rune")}</button> }}).collect_view()}</div>
                    {move || trees.iter().find(|t| t.id == b.read().runes.primary_style).cloned().map(|t| t.slots.into_iter().enumerate().map(|(row, runes)| view! {
                        <div class="rune-row">{runes.into_iter().map(|r| { let id = r.id; view! {
                            <button class="pickable" aria-pressed=move || (b.read().runes.perks[row] == id).to_string() on:click=move |_| b.update(|b| b.runes.perks[row] = id)>{rune_icon(&r.icon, &r.name, if row == 0 { "rune key" } else { "rune" })}</button> }}).collect_view()}</div>
                    }).collect_view())}
                </section>
                <section class="glass">
                    <h2>"Runas secundarias"</h2>
                    {
                        let list = trees2.clone();
                        view! { <div class="trees">{move || list.iter().filter(|t| t.id != b.read().runes.primary_style).map(|t| { let id = t.id; view! {
                            <button class="pickable" aria-pressed=move || (b.read().runes.sub_style == id).to_string() on:click=move |_| secondary(id)>{rune_icon(&t.icon, &t.name, "rune")}</button> }}).collect_view()}</div> }
                    }
                    {move || trees2.iter().find(|t| t.id == b.read().runes.sub_style).cloned().map(|t| (1..t.slots.len()).map(|row| { let t = t.clone(); view! {
                        <div class="rune-row">{t.slots[row].clone().into_iter().map(|r| { let (id, t) = (r.id, t.clone()); view! {
                            <button class="pickable" aria-pressed=move || b.read().runes.perks[4..6].contains(&id).to_string() on:click=move |_| pick_sub(&t, row, id)>{rune_icon(&r.icon, &r.name, "rune")}</button> }}).collect_view()}</div>
                    }}).collect_view())}
                    <h2>"Fragmentos"</h2>
                    {SHARDS.iter().enumerate().map(|(row, l)| view! {
                        <div class="rune-row">{l.iter().map(|(id, _, _)| { let id = *id; view! {
                            <button class="pickable" aria-pressed=move || (b.read().runes.perks[6 + row] == id).to_string() on:click=move |_| b.update(|b| b.runes.perks[6 + row] = id)>{shard(id, "rune small")}</button> }}).collect_view()}</div>
                    }).collect_view()}
                </section>
                <section class="glass">
                    <h2>"Hechizos"</h2>
                    <div class="rune-row">{spells.into_iter().map(|id| view! {
                        <button class="pickable" aria-pressed=move || b.read().spells.contains(&id).to_string()
                            on:click=move |_| b.update(|b| if !b.spells.contains(&id) { b.spells = [b.spells[1], id] })>{spell(id)}</button>
                    }).collect_view()}</div>
                    <h2>"Objetos"</h2>
                    <div class="slots">{SLOTS.into_iter().map(|(s, name)| view! {
                        <div class="slot" class:on=move || target.get() == s>
                            <button class="quiet" aria-pressed=move || (target.get() == s).to_string() on:click=move |_| target.set(s)>{name}</button>
                            <div class="icons">{move || items_of(&b.read(), s).into_iter().enumerate().map(|(i, id)| view! {
                                <button class="pickable" title="Quitar" on:click=move |_| b.update(|b| match items_mut(b, s) { Some(v) => { v.remove(i); } None => b.boots = None })>{item(id)}</button>
                            }).collect_view()}</div>
                        </div>
                    }).collect_view()}</div>
                    <label class="search">{icon(Icon::Search)}<input type="search" placeholder="Buscar objeto" aria-label="Buscar objeto" bind:value=query/></label>
                    <div class="shop">{move || found.get().into_iter().map(|i| view! { <button class="pickable" on:click=move |_| add(i.id)>{item(i.id)}</button> }).collect_view()}</div>
                </section>
            </div>
        </div>
    }
}
