use crate::{ctx, icons::{icon, role_icon, Icon}};
use leptos::prelude::*;
use model::*;

const CDN: &str = "https://ddragon.leagueoflegends.com/cdn";

fn image(url: String, name: String, class: &'static str) -> AnyView {
    view! { <img class=class src=url alt=name.clone() title=name loading="lazy" draggable="false"/> }.into_any()
}

pub fn portrait(id: ChampionId, class: &'static str) -> AnyView {
    let c = ctx();
    let (champ, v) = (c.champion(id), c.catalog.read_untracked().version.clone());
    if champ.key.is_empty() {
        return view! { <span class=format!("{class} blank") title="Desconocido"></span> }.into_any();
    }
    image(format!("{CDN}/{v}/img/champion/{}.png", champ.key), champ.name, class)
}

pub fn item(id: u32) -> AnyView {
    let c = ctx();
    let cat = c.catalog.read_untracked();
    let label = cat.items.get(&id).map_or_else(|| format!("Objeto {id}"), |i| format!("{} ({} de oro)", i.name, i.gold));
    image(format!("{CDN}/{}/img/item/{id}.png", cat.version), label, "item")
}

pub fn spell(id: u32) -> AnyView {
    let c = ctx();
    let cat = c.catalog.read_untracked();
    match cat.spells.get(&id) {
        Some(s) => image(format!("{CDN}/{}/img/spell/{}", cat.version, s.image), s.name.clone(), "item"),
        None => view! { <span class="item blank"></span> }.into_any(),
    }
}

pub fn rune_icon(icon: &str, name: &str, class: &'static str) -> AnyView {
    image(format!("{CDN}/img/{icon}"), name.into(), class)
}

pub fn shard(id: u32, class: &'static str) -> AnyView {
    match SHARDS.iter().flat_map(|r| r.iter()).find(|s| s.0 == id) {
        Some((_, name, file)) => image(format!("{CDN}/img/perk-images/StatMods/StatMods{file}Icon.png"), (*name).into(), class),
        None => view! { <span class="rune blank"></span> }.into_any(),
    }
}

pub fn rune(id: u32, class: &'static str) -> AnyView {
    let c = ctx();
    let cat = c.catalog.read_untracked();
    let found = cat.trees.iter().flat_map(|t| t.slots.iter().flatten()).find(|r| r.id == id).cloned();
    found.map_or_else(|| shard(id, class), |r| rune_icon(&r.icon, &r.name, class))
}

/// Balanza: lo que resta crece hacia la izquierda y lo que suma, a la derecha.
pub fn balance(reasons: &[Reason]) -> impl IntoView {
    let side = |good: bool| -> f64 { reasons.iter().filter(|r| (r.points > 0.0) == good).map(|r| r.points.abs()).sum() };
    let (plus, minus) = (side(true), side(false));
    // 8 puntos llenan un lado: la escala es igual en toda la lista.
    let width = |v: f64| format!("width:{:.1}%", (v / 8.0).min(1.0) * 50.0);
    view! {
        <span class="balance" role="img" aria-label=format!("A favor {plus:.1} puntos, en contra {minus:.1}")>
            <span class="minus" style=width(minus)></span><span class="plus" style=width(plus)></span>
        </span>
    }
}

/// "1 partida", "850 partidas", "370 mil partidas".
pub fn games(n: u32) -> String {
    match n {
        1 => "1 partida".into(),
        n if n >= 10_000 => format!("{} mil partidas", n / 1000),
        n => format!("{n} partidas"),
    }
}

pub fn confidence(c: Confidence, games: u32) -> String {
    let games = self::games(games);
    match c {
        Confidence::None => "Sin partidas en la base".into(),
        Confidence::Low => format!("Confianza baja, {games}"),
        Confidence::Medium => format!("Confianza media, {games}"),
        Confidence::High => format!("Confianza alta, {games}"),
    }
}

pub fn role_picker(value: impl Fn() -> Option<Role> + Copy + Send + Sync + 'static, set: impl Fn(Role) + Copy + 'static) -> impl IntoView {
    view! {
        <div class="roles slide" role="group" aria-label="Rol">
            {Role::ALL.into_iter().map(|r| view! {
                <button aria-pressed=move || (value() == Some(r)).to_string() title=r.label() aria-label=r.label() on:click=move |_| set(r)>{role_icon(r)}<span>{r.label()}</span></button>
            }).collect_view()}
        </div>
    }
}

#[component]
pub fn Status() -> impl IntoView {
    let c = ctx();
    let line = move || {
        let s = c.snap.read();
        let client = if s.draft.phase == Phase::Offline { "Cliente de LoL cerrado" } else { "Conectado a LoL" };
        let data = match s.collector.state {
            CollectorState::NoKey if s.global.seats > 0 => "datos de OP.GG".into(),
            CollectorState::NoKey => "sin clave de Riot".into(),
            CollectorState::Disabled => format!("{} partidas, descarga apagada", s.collector.matches),
            CollectorState::Running => format!("{} partidas, descargando", s.collector.matches),
            CollectorState::Paused => format!("{} partidas, en pausa mientras juegas", s.collector.matches),
            CollectorState::KeyRejected => "Riot rechazó la clave".into(),
            CollectorState::Waiting => format!("{} partidas. {}", s.collector.matches, s.collector.detail),
        };
        (client, data)
    };
    view! {
        <p class="status glass">
            <span class="dot" class:on=move || c.snap.read().draft.phase != Phase::Offline></span>
            <span>{move || line().0}</span>
            <span class="dim">{move || line().1}</span>
        </p>
    }
}

#[component]
pub fn Notice() -> impl IntoView {
    let c = ctx();
    view! {
        <div class="notice-area" role="status">
            {move || {
                let lines = c.notice.get();
                (!lines.is_empty()).then(|| view! {
                    <div class="notice glass">
                        <ul>{lines.into_iter().map(|(ok, t)| view! { <li class:bad=!ok>{icon(if ok { Icon::Check } else { Icon::Close })}{t}</li> }).collect_view()}</ul>
                        <button class="bare" title="Cerrar" aria-label="Cerrar" on:click=move |_| c.notice.set(vec![])>{icon(Icon::Close)}</button>
                    </div>
                })
            }}
        </div>
    }
}

/// Ilustración del campeón en foco, detrás del vidrio. La anterior se queda
/// debajo hasta que la nueva termina de cargar, para fundir sin parpadeo.
#[component]
pub fn Backdrop() -> impl IntoView {
    let c = ctx();
    let key = Memo::new(move |_| {
        let id = c.hero.get().or(c.settings.read().pool.first().copied())?;
        c.catalog.read().champions.get(&id).map(|x| x.key.clone())
    });
    let pair = Memo::new(move |old: Option<&(Option<String>, Option<String>)>| (key.get(), old.and_then(|o| o.0.clone())));
    let art = |key: String, class: &'static str| {
        let shown = RwSignal::new(class == "in");
        view! { <img alt="" draggable="false" class:in=move || shown.get() src=format!("{CDN}/img/champion/splash/{key}_0.jpg") on:load=move |_| shown.set(true)/> }
    };
    view! {
        <div class="backdrop" aria-hidden="true">
            {move || { let (now, before) = pair.get(); view! { {before.map(|k| art(k, "in"))}{now.map(|k| art(k, ""))} } }}
        </div>
    }
}
