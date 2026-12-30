mod appimage;
mod commands;
mod friends;
mod games;
mod images;
mod notices;
mod overlay;
mod shared;
mod shortcuts;
mod tray;
mod updates;
mod window;

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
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
    friends::Friends,
    instances::Instances,
    paths::Paths,
    settings::Settings,
    skins::Skins,
    wardrobe::Wardrobe,
};
use tauri::{Manager, RunEvent, async_runtime::JoinHandle};

static STARTED: OnceLock<Instant> = OnceLock::new();

pub struct AppState {
    paths: Paths,
    downloader: Downloader,
    accounts: Accounts,
    skins: Skins,
    wardrobe: Wardrobe,
    instances: Instances,
    content: Content,
    managed: Managed,
    friends: Friends,
    games: games::Games,
    settings_path: PathBuf,
    settings: Mutex<Settings>,
    config_path: PathBuf,
    login: Mutex<Option<JoinHandle<()>>>,
    last_errors: Mutex<HashMap<String, String>>,
    /// Uma mudança por vez nos itens de um jogo aberto.
    live: tokio::sync::Mutex<()>,
}

impl AppState {
    /// Aplica os mods que esperavam o jogo fechar.
    async fn apply_pending(&self, id: &str) -> launcher_core::Result<bool> {
        let _live = self.live.lock().await;
        self.content.apply_pending(id).await
    }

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

/// O app já se chamou Tru Launcher; aproveita as pastas daquela época.
fn adopt_old_name(dir: &Path) {
    let old = dir.with_file_name("io.github.jpcerchiari.trulauncher");
    if old.is_dir()
        && !dir.join("settings.json").exists()
        && !dir.join("instances").exists()
        && (!dir.exists() || std::fs::remove_dir(dir).is_ok())
        && let Err(e) = std::fs::rename(&old, dir)
    {
        eprintln!("não foi possível aproveitar {}: {e}", old.display());
    }
}

/// Quem acabou de instalar não tem novidades a ver. Antes da 1.2.0, a última
/// versão aberta não era anotada.
fn first_open(
    mut settings: Settings,
    path: &Path,
    config_dir: &Path,
    instances: &Instances,
) -> Settings {
    if settings.seen_version.is_none() {
        let used = path.exists()
            || config_dir.join("accounts.json").exists()
            || instances.list().is_ok_and(|all| !all.is_empty());
        let version = if used {
            "1.0.0"
        } else {
            env!("CARGO_PKG_VERSION")
        };
        settings.seen_version = Some(version.to_owned());
        if let Err(e) = settings.save(path) {
            eprintln!("preferências não salvas: {e}");
        }
    }
    settings
}

fn main() {
    STARTED.get_or_init(Instant::now);

    // A versão antiga pergunta isto à nova antes de se trocar por ela.
    if std::env::args().nth(1).as_deref() == Some("--version") {
        println!("{}", env!("CARGO_PKG_VERSION"));
        return;
    }

    // Sem o renderizador DMABUF, que quase dobra a RAM do launcher e causa
    // janelas em branco em algumas GPUs, não dá para usar `backdrop-filter`.
    // Sem o JIT, a interface abre no mesmo tempo com uns 20 MB a menos.
    for (name, value) in [("WEBKIT_DISABLE_DMABUF_RENDERER", "1"), ("JSC_useJIT", "0")] {
        if std::env::var_os(name).is_none() {
            // SAFETY: nenhuma outra thread foi criada até aqui.
            unsafe { std::env::set_var(name, value) };
        }
    }

    // SAFETY: nenhuma outra thread foi criada até aqui.
    unsafe { appimage::enter() };
    // O compositor usa este nome para achar o ícone e as regras da janela.
    gtk::glib::set_prgname(Some("tri-launcher"));

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, arguments, _| {
            if arguments.iter().any(|one| one == overlay::ARGUMENT) {
                overlay::toggle(app);
                friends::refresh(app);
            } else if !shortcuts::open(app, &arguments) {
                let _ = window::show(app);
            }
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
            commands::migration,
            commands::migrate_instance,
            commands::delete_instance,
            commands::open_instance_folder,
            commands::search,
            commands::content_details,
            commands::content,
            commands::add_content,
            commands::remove_content,
            commands::update_content,
            commands::content_updates,
            commands::performance_plan,
            commands::set_performance,
            commands::undo_content,
            commands::install_pack,
            commands::set_sounds,
            commands::set_discord,
            commands::set_notices,
            commands::set_enabled,
            commands::switch_running,
            commands::set_bedrock,
            commands::play_bedrock,
            commands::install_bedrock,
            commands::pick_bedrock,
            commands::import_bedrock,
            commands::apply_config,
            commands::play,
            commands::fix_problem,
            commands::list_places,
            commands::share_instance,
            commands::import_instance,
            commands::share_code,
            commands::read_code,
            commands::import_code,
            commands::pack_changes,
            commands::seen_news,
            commands::shortcut,
            commands::set_shortcut,
            commands::share_pack,
            commands::leave_pack,
            commands::approve_pack,
            commands::ping_server,
            commands::list_shots,
            commands::delete_shot,
            commands::show_shot,
            commands::set_background,
            commands::stop,
            commands::log,
            commands::login,
            commands::cancel_login,
            commands::set_active_account,
            commands::remove_account,
            commands::read_skin,
            commands::list_outfits,
            commands::pick_outfits,
            commands::outfit_of_player,
            commands::keep_current_skin,
            commands::set_outfit_slim,
            commands::remove_outfit,
            commands::wear_outfit,
            commands::list_capes,
            commands::wear_cape,
            commands::ui_ready,
            commands::check_update,
            commands::set_friends,
            commands::set_hide_ip,
            commands::space_usage,
            commands::clean_space,
            commands::add_friend,
            commands::accept_friend,
            commands::remove_friend,
            commands::friend_entry,
            commands::copy_friend,
            commands::add_running,
            commands::remove_running,
            commands::use_shader,
            commands::restart_game,
            commands::close_overlay,
            commands::show_launcher,
            commands::add_to_menu,
            commands::restart,
            commands::open_release,
        ])
        .register_asynchronous_uri_scheme_protocol("shot", |context, request, responder| {
            let app = context.app_handle().clone();
            tauri::async_runtime::spawn(async move {
                responder.respond(images::respond(app, request).await);
            });
        })
        .setup(|app| {
            // O atalho não abre o launcher, só o painel de um já aberto.
            if std::env::args().any(|one| one == overlay::ARGUMENT) {
                std::process::exit(0);
            }
            overlay::command();
            appimage::refresh_menu();
            let config_dir = app.path().app_config_dir()?;
            let paths = Paths::new(app.path().app_data_dir()?);
            for dir in [&config_dir, &paths.root] {
                adopt_old_name(dir);
            }
            let settings_path = config_dir.join("settings.json");
            let settings = Settings::load(&settings_path).unwrap_or_else(|e| {
                eprintln!("preferências ignoradas: {e}");
                Settings::default()
            });
            let instances = Instances::new(paths.root.join("instances"));
            let settings = first_open(settings, &settings_path, &config_dir, &instances);
            shortcuts::refresh(&instances);
            let downloader = Downloader::new()?;
            let accounts = Accounts::new(
                downloader.client().clone(),
                option_env!("TRI_CLIENT_ID").map(str::to_owned),
                Endpoints::default(),
                config_dir.join("accounts.json"),
            );
            app.manage(AppState {
                managed: Managed::new(&paths),
                friends: friends::open(app.handle(), &config_dir)?,
                skins: Skins::new(downloader.client().clone(), paths.root.join("skins")),
                wardrobe: Wardrobe::new(paths.root.join("wardrobe")),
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
                live: tokio::sync::Mutex::new(()),
            });
            app.manage(updates::Updates::new()?);
            window::show(app.handle())?;
            updates::start(app.handle());
            app.manage(shared::Shared::default());
            friends::start(app.handle());
            shared::start(app.handle());
            shortcuts::open(app.handle(), &std::env::args().collect::<Vec<_>>());
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("falha ao iniciar o Tri Launcher")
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
