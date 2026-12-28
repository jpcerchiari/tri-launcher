use std::{
    path::PathBuf,
    sync::{Mutex, OnceLock},
    time::Instant,
};

use launcher_core::settings::{Settings, Theme};
use serde::Serialize;
use tauri::{Manager, State, WebviewUrl, WebviewWindowBuilder, window::Color};

static STARTED: OnceLock<Instant> = OnceLock::new();

struct AppState {
    settings_path: PathBuf,
    settings: Mutex<Settings>,
}

#[derive(Serialize)]
struct Bootstrap {
    theme: Theme,
    /// Em compositores tiling, minimizar e maximizar não fazem sentido.
    tiling: bool,
}

#[tauri::command]
fn bootstrap(state: State<'_, AppState>) -> Bootstrap {
    Bootstrap {
        theme: state.settings.lock().unwrap().theme,
        tiling: is_tiling(&std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default()),
    }
}

#[tauri::command]
fn set_theme(state: State<'_, AppState>, theme: Theme) -> Result<(), String> {
    let mut settings = state.settings.lock().unwrap();
    let mut updated = settings.clone();
    updated.theme = theme;
    updated
        .save(&state.settings_path)
        .map_err(|e| e.to_string())?;
    *settings = updated;
    Ok(())
}

/// Chamado depois do primeiro quadro desenhado. `scripts/measure.sh` lê esta linha.
#[tauri::command]
fn ui_ready() {
    if let (Some(started), Some(_)) = (STARTED.get(), std::env::var_os("TRU_BENCH")) {
        println!("ui_ready_ms={}", started.elapsed().as_millis());
    }
}

fn is_tiling(desktop: &str) -> bool {
    desktop.split(':').any(|name| {
        ["hyprland", "sway", "i3", "niri", "river"].contains(&name.to_ascii_lowercase().as_str())
    })
}

fn main() {
    STARTED.get_or_init(Instant::now);

    // O renderizador DMABUF do WebKitGTK quase dobra a RAM do launcher e causa
    // janelas em branco em algumas GPUs. Sem ele, não dá para usar `backdrop-filter`.
    const DMABUF: &str = "WEBKIT_DISABLE_DMABUF_RENDERER";
    if std::env::var_os(DMABUF).is_none() {
        // SAFETY: nenhuma outra thread foi criada até aqui.
        unsafe { std::env::set_var(DMABUF, "1") };
    }

    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![bootstrap, set_theme, ui_ready])
        .setup(|app| {
            let settings_path = app.path().app_config_dir()?.join("settings.json");
            let settings = Settings::load(&settings_path).unwrap_or_else(|e| {
                eprintln!("preferências ignoradas: {e}");
                Settings::default()
            });
            let theme = settings.theme;
            app.manage(AppState {
                settings_path,
                settings: Mutex::new(settings),
            });

            // O tema entra antes do primeiro quadro para a janela não piscar.
            let background = match theme {
                Theme::Light => Color(247, 247, 248, 255),
                Theme::System | Theme::Dark => Color(14, 15, 17, 255),
            };
            WebviewWindowBuilder::new(app, "main", WebviewUrl::default())
                .title("Tru Launcher")
                .inner_size(1080.0, 700.0)
                .min_inner_size(480.0, 360.0)
                .decorations(false)
                .background_color(background)
                .initialization_script(format!(
                    "document.documentElement.dataset.theme = '{}';",
                    theme.as_str()
                ))
                .build()?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("falha ao iniciar o Tru Launcher");
}

#[cfg(test)]
mod tests {
    use super::is_tiling;

    #[test]
    fn detects_tiling_desktops() {
        assert!(is_tiling("Hyprland"));
        assert!(is_tiling("sway:wlroots"));
        assert!(!is_tiling("GNOME"));
        assert!(!is_tiling(""));
    }
}
