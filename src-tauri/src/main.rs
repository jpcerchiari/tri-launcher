mod commands;
mod games;
mod tray;
mod window;

use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Mutex, OnceLock},
    time::Instant,
};

use launcher_core::{
    accounts::{Accounts, Endpoints},
    bedrock::{Bedrock, Engine},
    bedrock_engine::Managed,
    config::GameConfig,
    content::Content,
    download::Downloader,
    files,
    instances::Instances,
    paths::Paths,
    settings::Settings,
};
use tauri::{Manager, RunEvent, async_runtime::JoinHandle};

static STARTED: OnceLock<Instant> = OnceLock::new();

pub struct AppState {
    paths: Paths,
    downloader: Downloader,
    accounts: Accounts,
    instances: Instances,
    content: Content,
    managed: Managed,
    games: games::Games,
    settings_path: PathBuf,
    settings: Mutex<Settings>,
    config_path: PathBuf,
    login: Mutex<Option<JoinHandle<()>>>,
    last_errors: Mutex<HashMap<String, String>>,
}

impl AppState {
    fn config(&self) -> launcher_core::Result<GameConfig> {
        files::read_or_default(&self.config_path)
    }

    /// Preferências do Bedrock, com o prefixo do motor em uso.
    fn bedrock(&self) -> Bedrock {
        let mut bedrock = self.settings.lock().unwrap().bedrock.clone();
        if bedrock.engine == Engine::Managed {
            bedrock.prefix = self.managed.prefix().display().to_string();
        }
        bedrock
    }

    /// Guarda o último erro porque a janela pode não existir quando ele ocorre.
    fn set_last_error(&self, id: &str, error: Option<String>) {
        let mut errors = self.last_errors.lock().unwrap();
        match error {
            Some(error) => errors.insert(id.to_owned(), error),
            None => errors.remove(id),
        };
    }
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
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            let _ = window::show(app);
        }))
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            commands::snapshot,
            commands::versions,
            commands::loader_versions,
            commands::set_theme,
            commands::set_config,
            commands::create_instance,
            commands::update_instance,
            commands::duplicate_instance,
            commands::delete_instance,
            commands::open_instance_folder,
            commands::search,
            commands::content,
            commands::add_content,
            commands::remove_content,
            commands::update_content,
            commands::undo_content,
            commands::install_pack,
            commands::set_sounds,
            commands::set_bedrock,
            commands::play_bedrock,
            commands::install_bedrock,
            commands::pick_bedrock,
            commands::import_bedrock,
            commands::apply_config,
            commands::play,
            commands::stop,
            commands::log,
            commands::login,
            commands::cancel_login,
            commands::set_active_account,
            commands::remove_account,
            commands::ui_ready,
        ])
        .setup(|app| {
            let config_dir = app.path().app_config_dir()?;
            let paths = Paths::new(app.path().app_data_dir()?);
            let settings_path = config_dir.join("settings.json");
            let settings = Settings::load(&settings_path).unwrap_or_else(|e| {
                eprintln!("preferências ignoradas: {e}");
                Settings::default()
            });
            let downloader = Downloader::new()?;
            let accounts = Accounts::new(
                downloader.client().clone(),
                option_env!("TRU_CLIENT_ID").map(str::to_owned),
                Endpoints::default(),
                config_dir.join("accounts.json"),
            );
            let instances = Instances::new(paths.root.join("instances"));
            app.manage(AppState {
                managed: Managed::new(&paths),
                content: Content::new(&paths, downloader.clone(), instances.clone()),
                instances,
                paths,
                downloader,
                accounts,
                games: games::Games::default(),
                settings_path,
                settings: Mutex::new(settings),
                config_path: config_dir.join("game-config.json"),
                login: Mutex::new(None),
                last_errors: Mutex::new(HashMap::new()),
            });
            window::show(app.handle())?;
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("falha ao iniciar o Tru Launcher")
        .run(|app, event| {
            // Sem janela durante o jogo, o launcher continua vivo até ele fechar.
            if let RunEvent::ExitRequested {
                api, code: None, ..
            } = event
                && app.state::<AppState>().games.any_running()
            {
                api.prevent_exit();
            }
        });
}
