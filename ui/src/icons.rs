//! Iconos de trazo: Lucide (ISC, ver docs/LICENSE-lucide.txt) y roles propios.
use leptos::prelude::*;
use model::Role;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Swords, Users, Layers, History, Settings, Search, Export, Rune, Item, Spell, Hide, Edit, Copy, Trash, Close, Shrink, Grow, Plus, Check, Up, Down, Key, Top, Jungle, Middle, Bottom, Support,
}
use Icon::*;

fn paths(i: Icon) -> &'static str {
    match i {
        Swords => r#"<path d="m13 19 6-6"/><path d="M14.5 17.5 3.586 6.586A2 2 0 0 1 3 5.172V3h2.172a2 2 0 0 1 1.414.586L17.5 14.5"/><path d="m14.828 6.172 2.586-2.586A2 2 0 0 1 18.828 3H21v2.172a2 2 0 0 1-.586 1.414l-2.586 2.586"/><path d="m16 16 4 4"/><path d="m19 21 2-2"/><path d="m5 14 4 4"/><path d="m5 21-2-2"/><path d="M7.5 16.5 4 20"/>"#,
        Users => r#"<path d="M18 21a8 8 0 0 0-16 0"/><circle cx="10" cy="8" r="5"/><path d="M22 20c0-3.37-2-6.5-4-8a5 5 0 0 0-.45-8.3"/>"#,
        Layers => r#"<path d="M12.83 2.18a2 2 0 0 0-1.66 0L2.6 6.08a1 1 0 0 0 0 1.83l8.58 3.91a2 2 0 0 0 1.66 0l8.58-3.9a1 1 0 0 0 0-1.83z"/><path d="M2 12a1 1 0 0 0 .58.91l8.6 3.91a2 2 0 0 0 1.65 0l8.58-3.9A1 1 0 0 0 22 12"/><path d="M2 17a1 1 0 0 0 .58.91l8.6 3.91a2 2 0 0 0 1.65 0l8.58-3.9A1 1 0 0 0 22 17"/>"#,
        History => r#"<path d="M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8"/><path d="M3 3v5h5"/><path d="M12 7v5l4 2"/>"#,
        Settings => r#"<path d="M14 17H5"/><path d="M19 7h-9"/><circle cx="17" cy="17" r="3"/><circle cx="7" cy="7" r="3"/>"#,
        Search => r#"<path d="m21 21-4.34-4.34"/><circle cx="11" cy="11" r="8"/>"#,
        Export => r#"<path d="M12 3v12"/><path d="m17 8-5-5-5 5"/><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/>"#,
        Rune => r#"<path d="M10.5 3 8 9l4 13 4-13-2.5-6"/><path d="M17 3a2 2 0 0 1 1.6.8l3 4a2 2 0 0 1 .013 2.382l-7.99 10.986a2 2 0 0 1-3.247 0l-7.99-10.986A2 2 0 0 1 2.4 7.8l2.998-3.997A2 2 0 0 1 7 3z"/><path d="M2 9h20"/>"#,
        Item => r#"<path d="M20 13c0 5-3.5 7.5-7.66 8.95a1 1 0 0 1-.67-.01C7.5 20.5 4 18 4 13V6a1 1 0 0 1 1-1c2 0 4.5-1.2 6.24-2.72a1.17 1.17 0 0 1 1.52 0C14.51 3.81 17 5 19 5a1 1 0 0 1 1 1z"/>"#,
        Spell => r#"<path d="M15.914 4a1.5 1.5 0 0 0-2.474-1.561l-9 9A1.5 1.5 0 0 0 5.5 14h4.002a.5.5 0 0 1 .471.666L8.086 20a1.5 1.5 0 0 0 2.475 1.56l9-9A1.5 1.5 0 0 0 18.5 10h-3.997a.5.5 0 0 1-.472-.667z"/>"#,
        Hide => r#"<path d="M10.733 5.076a10.744 10.744 0 0 1 11.205 6.575 1 1 0 0 1 0 .696 10.8 10.8 0 0 1-1.444 2.49"/><path d="M14.084 14.158a3 3 0 0 1-4.242-4.242"/><path d="M17.479 17.499a10.75 10.75 0 0 1-15.417-5.151 1 1 0 0 1 0-.696 10.75 10.75 0 0 1 4.446-5.143"/><path d="m2 2 20 20"/>"#,
        Edit => r#"<path d="M21.174 6.812a1 1 0 0 0-3.986-3.987L3.842 16.174a2 2 0 0 0-.5.83l-1.321 4.352a.5.5 0 0 0 .623.622l4.353-1.32a2 2 0 0 0 .83-.497z"/><path d="m15 5 4 4"/>"#,
        Copy => r#"<rect width="14" height="14" x="8" y="8" rx="2" ry="2"/><path d="M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2"/>"#,
        Trash => r#"<path d="M10 11v6"/><path d="M14 11v6"/><path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6"/><path d="M3 6h18"/><path d="M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2"/>"#,
        Close => r#"<path d="M18 6 6 18"/><path d="m6 6 12 12"/>"#,
        Shrink => r#"<path d="m14 10 7-7"/><path d="M20 10h-6V4"/><path d="m3 21 7-7"/><path d="M4 14h6v6"/>"#,
        Grow => r#"<path d="M15 3h6v6"/><path d="m21 3-7 7"/><path d="m3 21 7-7"/><path d="M9 21H3v-6"/>"#,
        Plus => r#"<path d="M5 12h14"/><path d="M12 5v14"/>"#,
        Check => r#"<path d="M20 6 9 17l-5-5"/>"#,
        Up => r#"<path d="M16 7h6v6"/><path d="m22 7-8.5 8.5-5-5L2 17"/>"#,
        Down => r#"<path d="M16 17h6v-6"/><path d="m22 17-8.5-8.5-5 5L2 7"/>"#,
        Key => r#"<path d="M2.586 17.414A2 2 0 0 0 2 18.828V21a1 1 0 0 0 1 1h3a1 1 0 0 0 1-1v-1a1 1 0 0 1 1-1h1a1 1 0 0 0 1-1v-1a1 1 0 0 1 1-1h.172a2 2 0 0 0 1.414-.586l.814-.814a6.5 6.5 0 1 0-4-4z"/><circle cx="16.5" cy="7.5" r=".5" fill="currentColor"/>"#,
        Top => r#"<path d="M4 16V6a2 2 0 0 1 2-2h10"/><path d="M20 10v8a2 2 0 0 1-2 2h-8" opacity=".5"/>"#,
        Jungle => r#"<path d="M5 3c3.5 4 5.500 9 5.500 18"/><path d="M19 3c-3.500 4-5.500 9-5.500 18"/><path d="M12 3v7"/><path d="M3.500 11c2 1.500 3.200 3.500 3.800 6"/><path d="M20.500 11c-2 1.500-3.200 3.500-3.800 6"/>"#,
        Middle => r#"<path d="M5 19 19 5"/><path d="M4 12V6a2 2 0 0 1 2-2h6" opacity=".5"/><path d="M20 12v6a2 2 0 0 1-2 2h-6" opacity=".5"/>"#,
        Bottom => r#"<path d="M20 8v10a2 2 0 0 1-2 2H8"/><path d="M4 14V6a2 2 0 0 1 2-2h8" opacity=".5"/>"#,
        Support => r#"<path d="M12 21V9"/><path d="M12 9 8.500 5.500 12 2.500l3.500 3z"/><path d="M12 13c-4 0-7.500-1.500-9-5 3.500 0 6 .5 7.500 2.500"/><path d="M12 13c4 0 7.500-1.500 9-5-3.500 0-6 .5-7.500 2.500"/>"#,
    }
}

/// Decorativo: el texto o el `aria-label` del botón dicen qué hace.
pub fn icon(i: Icon) -> impl IntoView {
    view! { <svg class="icon" viewBox="0 0 24 24" aria-hidden="true" inner_html=paths(i)></svg> }
}

pub fn role_icon(r: Role) -> impl IntoView {
    icon([Top, Jungle, Middle, Bottom, Support][r.index()])
}
