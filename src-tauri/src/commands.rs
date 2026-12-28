use std::{collections::HashMap, process::Command};

use launcher_core::{
    accounts::AccountList,
    config::GameConfig,
    files,
    install::manifest,
    instances::Instance,
    loaders::{self, Kind, Loader, LoaderVersion},
    settings::Theme,
    version::Manifest,
};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::{
    AppState, STARTED,
    games::{self, Status},
};

type Reply<T> = Result<T, String>;

fn text(error: impl ToString) -> String {
    error.to_string()
}

#[derive(Serialize)]
pub struct Snapshot {
    /// Em compositores tiling, minimizar e maximizar não fazem sentido.
    tiling: bool,
    total_memory_mb: u64,
    can_login: bool,
    can_play: bool,
    accounts: AccountList,
    config: GameConfig,
    instances: Vec<Instance>,
    status: HashMap<String, Status>,
    errors: HashMap<String, String>,
}

#[tauri::command]
pub fn snapshot(state: State<'_, AppState>) -> Reply<Snapshot> {
    let accounts = state.accounts.list().map_err(text)?;
    Ok(Snapshot {
        tiling: is_tiling(&std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default()),
        total_memory_mb: total_memory_mb(),
        can_login: state.accounts.can_login(),
        can_play: accounts.active.is_some() || games::demo(),
        accounts,
        config: state.config().map_err(text)?,
        instances: state.instances.list().map_err(text)?,
        status: state.games.status(),
        errors: state.last_errors.lock().unwrap().clone(),
    })
}

#[tauri::command]
pub async fn versions(state: State<'_, AppState>) -> Reply<Manifest> {
    manifest(&state.downloader, &state.paths)
        .await
        .map_err(text)
}

#[tauri::command]
pub async fn loader_versions(
    state: State<'_, AppState>,
    kind: Kind,
    minecraft: String,
) -> Reply<Vec<LoaderVersion>> {
    loaders::versions(&state.downloader, kind, &minecraft)
        .await
        .map_err(text)
}

#[tauri::command]
pub fn set_theme(state: State<'_, AppState>, theme: Theme) -> Reply<()> {
    let mut settings = state.settings.lock().unwrap();
    let mut updated = settings.clone();
    updated.theme = theme;
    updated.save(&state.settings_path).map_err(text)?;
    *settings = updated;
    Ok(())
}

#[tauri::command]
pub fn set_config(state: State<'_, AppState>, config: GameConfig) -> Reply<()> {
    files::write_json(&state.config_path, &config).map_err(text)
}

#[tauri::command]
pub fn create_instance(
    app: AppHandle,
    state: State<'_, AppState>,
    name: String,
    version: String,
    loader: Option<Loader>,
) -> Reply<String> {
    let config = state.config().map_err(text)?;
    let instance = state
        .instances
        .create(&name, &version, loader, &config)
        .map_err(text)?;
    games::changed(&app);
    Ok(instance.id)
}

#[tauri::command]
pub fn update_instance(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    name: String,
    memory_mb: Option<u32>,
    jvm_args: Vec<String>,
) -> Reply<()> {
    let mut instance = state.instances.get(&id).map_err(text)?;
    instance.name = name.trim().to_owned();
    instance.memory_mb = memory_mb;
    instance.jvm_args = jvm_args;
    state.instances.save(&instance).map_err(text)?;
    games::changed(&app);
    Ok(())
}

fn ensure_idle(state: &AppState, id: &str) -> Reply<()> {
    if state.games.is_active(id) {
        return Err("feche o jogo antes de fazer isso".to_owned());
    }
    Ok(())
}

#[tauri::command(async)]
pub fn duplicate_instance(app: AppHandle, state: State<'_, AppState>, id: String) -> Reply<String> {
    ensure_idle(&state, &id)?;
    let copy = state.instances.duplicate(&id).map_err(text)?;
    games::changed(&app);
    Ok(copy.id)
}

#[tauri::command(async)]
pub fn delete_instance(app: AppHandle, state: State<'_, AppState>, id: String) -> Reply<()> {
    ensure_idle(&state, &id)?;
    state.instances.delete(&id).map_err(text)?;
    games::changed(&app);
    Ok(())
}

#[tauri::command]
pub fn open_instance_folder(state: State<'_, AppState>, id: String) -> Reply<()> {
    let dir = state.instances.game_dir(&id).map_err(text)?;
    std::fs::create_dir_all(&dir).map_err(text)?;
    open(&dir.to_string_lossy())
}

#[tauri::command]
pub fn apply_config(app: AppHandle, id: String) {
    games::apply_config(&app, id);
}

#[tauri::command]
pub fn play(app: AppHandle, id: String) {
    games::play(&app, id);
}

#[tauri::command]
pub fn stop(state: State<'_, AppState>, id: String) {
    state.games.stop(&id);
}

#[tauri::command]
pub fn log(state: State<'_, AppState>, id: String) -> Vec<String> {
    state.games.log(&id)
}

#[derive(Serialize)]
pub struct LoginCode {
    code: String,
    url: String,
}

/// Abre a página da Microsoft e devolve o código que a pessoa digita nela. O
/// resultado chega depois, no evento `login`.
#[tauri::command]
pub async fn login(app: AppHandle, state: State<'_, AppState>) -> Reply<LoginCode> {
    cancel_login(app.state());
    let code = state.accounts.start_login().await.map_err(text)?;
    let reply = LoginCode {
        code: code.user_code.clone(),
        url: code.verification_uri.clone(),
    };
    let handle = app.clone();
    let task = tauri::async_runtime::spawn(async move {
        let result = handle
            .state::<AppState>()
            .accounts
            .finish_login(&code)
            .await;
        let _ = handle.emit("login", result.err().map(text));
        games::changed(&handle);
    });
    *state.login.lock().unwrap() = Some(task);
    if reply.url.starts_with("https://") {
        // Se o navegador não abrir, a interface ainda mostra o endereço.
        let _ = open(&reply.url);
    }
    Ok(reply)
}

#[tauri::command]
pub fn cancel_login(state: State<'_, AppState>) {
    if let Some(task) = state.login.lock().unwrap().take() {
        task.abort();
    }
}

#[tauri::command]
pub fn set_active_account(app: AppHandle, state: State<'_, AppState>, uuid: String) -> Reply<()> {
    state.accounts.set_active(&uuid).map_err(text)?;
    games::changed(&app);
    Ok(())
}

#[tauri::command]
pub async fn remove_account(app: AppHandle, state: State<'_, AppState>, uuid: String) -> Reply<()> {
    state.accounts.remove(&uuid).await.map_err(text)?;
    games::changed(&app);
    Ok(())
}

/// Chamado depois do primeiro quadro desenhado. `scripts/measure.sh` lê esta linha.
#[tauri::command]
pub fn ui_ready() {
    if let (Some(started), Some(_)) = (STARTED.get(), std::env::var_os("TRU_BENCH")) {
        println!("ui_ready_ms={}", started.elapsed().as_millis());
    }
}

fn open(target: &str) -> Reply<()> {
    let mut child = Command::new("xdg-open")
        .arg(target)
        .env_remove("WEBKIT_DISABLE_DMABUF_RENDERER")
        .spawn()
        .map_err(|e| format!("não foi possível abrir {target}: {e}"))?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

fn total_memory_mb() -> u64 {
    std::fs::read_to_string("/proc/meminfo")
        .ok()
        .and_then(|info| {
            let line = info.lines().find(|line| line.starts_with("MemTotal:"))?;
            line.split_whitespace().nth(1)?.parse::<u64>().ok()
        })
        .map_or(8192, |kb| kb / 1024)
}

fn is_tiling(desktop: &str) -> bool {
    desktop.split(':').any(|name| {
        ["hyprland", "sway", "i3", "niri", "river"].contains(&name.to_ascii_lowercase().as_str())
    })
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
