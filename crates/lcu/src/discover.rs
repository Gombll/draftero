use crate::Endpoint;
use std::path::{Path, PathBuf};
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, RefreshKind, System, UpdateKind};

/// Busca el lockfile del cliente. `custom` es la carpeta indicada en Ajustes.
pub fn find_endpoint(custom: Option<&Path>) -> Option<Endpoint> {
    #[cfg(debug_assertions)]
    if let Ok(port) = std::env::var("DRAFTERO_FAKE_PORT") {
        return Some(Endpoint::new(port.parse().ok()?, "prueba", false));
    }
    // El proceso manda: un lockfile viejo puede sobrevivir a un cierre brusco.
    let running = client_dirs();
    if running.is_empty() {
        return None;
    }
    running.into_iter().chain(custom.map(Path::to_path_buf)).chain(configured_dir())
        .chain([PathBuf::from(r"C:\Riot Games\League of Legends")])
        .find_map(|dir| Endpoint::from_lockfile(&std::fs::read_to_string(dir.join("lockfile")).ok()?))
}

fn client_dirs() -> Vec<PathBuf> {
    let Ok(mut sys) = System::new_with_specifics(RefreshKind::nothing()) else { return vec![] };
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing().with_exe(UpdateKind::Always));
    sys.processes().values()
        .filter(|p| p.name().to_string_lossy().starts_with("LeagueClient"))
        .map(|p| p.exe().and_then(Path::parent).map(Path::to_path_buf).unwrap_or_default())
        .collect()
}

fn configured_dir() -> Option<PathBuf> {
    let name = "league_of_legends.live";
    let file = format!(r"C:\ProgramData\Riot Games\Metadata\{name}\{name}.product_settings.yaml");
    parse_install_path(&std::fs::read_to_string(file).ok()?)
}

fn parse_install_path(yaml: &str) -> Option<PathBuf> {
    yaml.lines().find_map(|l| {
        let path = l.trim().strip_prefix("product_install_full_path:")?.trim().trim_matches(['"', '\'']);
        (!path.is_empty()).then(|| PathBuf::from(path))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn install_path() {
        let y = "a: 1\nproduct_install_full_path: \"D:/Juegos/League of Legends\"\n";
        assert_eq!(parse_install_path(y), Some(PathBuf::from("D:/Juegos/League of Legends")));
        assert_eq!(parse_install_path("product_install_full_path: \"\""), None);
    }
}
