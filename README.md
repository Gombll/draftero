# Draftero

Ayudante de draft para League of Legends. Uso personal, 100 % local, sin anuncios.
Sigue tu selección, sugiere bans y campeones con sus motivos, y exporta runas, objetos y hechizos cuando tú lo pides.

## Primer uso

1. Abre `draftero.exe` (tiene que estar junto a `WebView2Loader.dll`).
2. En **Ajustes**, elige tu rol y tus campeones.
3. Opcional: pega tu clave de Riot para sumar partidas de LAN y LAS. Ver `docs/solicitud-riot.md`.

Sin clave usa las estadísticas públicas de OP.GG, que descarga sola al abrirse.

## Qué hace y qué no hace

- Escribe en el cliente **solo tras un clic**: una página de runas llamada «Draftero», conjuntos de objetos propios y tus dos hechizos. No modifica ni borra nada que no haya creado.
- No acepta partidas, no elige, no banea, no lee memoria, no simula teclas y no muestra nombres de jugadores.
- La clave se guarda en el Administrador de credenciales de Windows. Las partidas, en `%APPDATA%\local.draftero.app`.
- Riot no da soporte oficial a la API del cliente ni aclara si exportar runas está permitido. Ninguna app puede garantizar que no haya sanciones.

## De dónde salen los datos

- **OP.GG** (`https://mcp-api.op.gg/mcp`, su [servidor público oficial](https://github.com/opgginc/opgg-mcp)): victorias por rol, tres mejores y tres peores rivales de línea, mejores compañeros y una build por campeón. Abarca todas las regiones y rangos.
  Se pide una lista al día y el detalle de cada campeón cada tres días o al cambiar el parche, con 4 segundos entre consultas. La primera descarga completa tarda unos 20 minutos, empezando por tus campeones y tu rol. Solo se envían el campeón y el rol.
  Es un servicio ajeno: puede cambiar o cerrar. Sus términos lo limitan a uso personal y no comercial, así que no distribuyas la app con esta fuente. Se apaga en Ajustes.
- **Riot** (con tu clave): partidas de LAN y LAS. Corrigen los datos de OP.GG hacia tu región a medida que se acumulan.

## Fiabilidad

Sin OP.GG y con menos de unas 5000 partidas propias las estadísticas no superan al azar, por eso la confianza aparece como baja. Con OP.GG la confianza es media mientras no se conozca tu enfrentamiento de línea.
La API personal permite unas 3000 peticiones por hora. Para medir el modelo con tus datos:

    cargo run --release -p data --example evaluar -- "%APPDATA%\local.draftero.app\draftero.sqlite" 16.24 16.23

`loss` debe quedar por debajo de `coin`.

Al salir un parche, reinicia la app para cargar los datos nuevos.

## Desarrollo

Rust y MinGW están en `~/.cargo` y `~/toolchains`, fuera del PATH. Desde Git Bash:

    source scripts/env.sh
    cargo test                          # todas las pruebas
    bash scripts/tls-check.sh           # certificado autofirmado
    cargo test -p collector -- --ignored # catálogo y OP.GG reales
    bash scripts/build.sh               # versión final en dist/

Para probar sin LoL: `cargo run -p fakelcu` y, en otra terminal, `DRAFTERO_FAKE_PORT=5123 cargo run -p draftero` (solo en desarrollo).

| Carpeta | Contenido |
|---|---|
| `crates/model` | Tipos compartidos |
| `crates/lcu` | Conexión con el cliente y exportación |
| `crates/engine` | Puntuación, builds y evaluación |
| `crates/collector` | Catálogo del parche, OP.GG y descarga de partidas |
| `crates/data` | SQLite |
| `crates/fakelcu` | Cliente simulado para pruebas |
| `app` | Ventana de escritorio (Tauri) |
| `ui` | Interfaz (Leptos) |

Diseño: vidrio con refracción (`ui/dist/lens.svg`) sobre la ilustración del campeón, que se carga de Data Dragon. Iconos de [Lucide](https://lucide.dev) (ISC) y tipografía Hanken Grotesk (OFL), incluidos en la app.

Los atributos de daño y resistencia vienen de CommunityDragon, un proyecto comunitario. Si no responde, se usan las etiquetas de Data Dragon.

Draftero isn't endorsed by Riot Games and doesn't reflect the views or opinions of Riot Games or anyone officially involved in producing or managing Riot Games properties. Riot Games, and all associated properties are trademarks or registered trademarks of Riot Games, Inc.
