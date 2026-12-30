use std::{collections::HashMap, path::PathBuf};

use launcher_core::{
    accounts::AccountList,
    bedrock::{self, Bedrock, Imported},
    config::GameConfig,
    content::{
        Changes, Code, Entry, Level, Migration, Outcome, Pending, Plan, Preview, Shared,
        State as ContentState, Update as ContentUpdate,
    },
    crash::{Fix, Problem},
    files, friends,
    install::manifest,
    instances::Instance,
    loaders::{self, Kind, Loader, LoaderVersion},
    modrinth::{Details, ProjectType, SearchPage, Target},
    outside,
    places::{self, Join, Place, Players},
    screenshots::{self, Shot},
    settings::{Settings, Theme},
    skins::Skin,
    space::{self, Usage},
    version::Manifest,
    wardrobe::{Outfit, data_url},
};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;

use crate::{
    AppState, STARTED, appimage,
    games::{self, Reservation, Status},
    notices, overlay, shortcuts,
    updates::{self, Update, Updates},
    window,
};

type Reply<T> = Result<T, String>;

/// Erro como frase, para a interface.
pub fn text(error: impl ToString) -> String {
    let error = error.to_string();
    let mut letters = error.chars();
    let first = letters.next().into_iter().flat_map(char::to_uppercase);
    let mut sentence: String = first.chain(letters).collect();
    if !sentence.ends_with(['.', '!', '?', '…']) {
        sentence.push('.');
    }
    sentence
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
    sounds: bool,
    /// Se mostra o jogo no Discord; `None` em builds sem o aplicativo de lá.
    discord: Option<bool>,
    /// Se mostra avisos por cima do jogo.
    notices: bool,
    bedrock: Bedrock,
    /// O que falta para abrir o Bedrock.
    bedrock_missing: Option<&'static str>,
    protons: Vec<PathBuf>,
    instances: Vec<Instance>,
    status: HashMap<String, Status>,
    errors: HashMap<String, String>,
    problems: HashMap<String, Vec<Problem>>,
    version: &'static str,
    /// Última versão com as novidades vistas.
    seen_version: Option<String>,
    friends: friends::View,
    /// Comando do painel sobre o jogo; `None` se o sistema não o permite.
    overlay: Option<String>,
    /// Builds locais não se atualizam.
    can_update: bool,
    /// Se está no menu de aplicativos; `None` fora de um AppImage.
    in_menu: Option<bool>,
    update: Update,
}

#[tauri::command]
pub fn snapshot(state: State<'_, AppState>, updates: State<'_, Updates>) -> Reply<Snapshot> {
    let accounts = state.accounts.list().map_err(text)?;
    let settings = state.settings.lock().unwrap().clone();
    Ok(Snapshot {
        sounds: settings.sounds,
        notices: !settings.hide_notices,
        discord: games::discord_app().map(|_| !settings.hide_activity),
        bedrock_missing: settings.bedrock.missing(&state.managed),
        bedrock: settings.bedrock,
        protons: bedrock::protons(),
        tiling: is_tiling(&std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default()),
        total_memory_mb: total_memory_mb(),
        can_login: state.accounts.can_login(),
        can_play: accounts.active.is_some() || games::demo(),
        accounts,
        config: state.config().map_err(text)?,
        instances: state.instances.list().map_err(text)?,
        status: state.games.status(),
        errors: state.last_errors.lock().unwrap().clone(),
        problems: state.games.problems(),
        version: env!("CARGO_PKG_VERSION"),
        seen_version: settings.seen_version,
        friends: state.friends.view(),
        overlay: overlay::command(),
        can_update: updates::enabled(),
        in_menu: appimage::in_menu(),
        update: updates.state(),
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

fn change_settings(state: &AppState, change: impl FnOnce(&mut Settings)) -> Reply<()> {
    let mut settings = state.settings.lock().unwrap();
    let mut updated = settings.clone();
    change(&mut updated);
    updated.save(&state.settings_path).map_err(text)?;
    *settings = updated;
    Ok(())
}

#[tauri::command]
pub fn set_theme(state: State<'_, AppState>, theme: Theme) -> Reply<()> {
    change_settings(&state, |settings| settings.theme = theme)
}

#[tauri::command]
pub fn set_sounds(app: AppHandle, state: State<'_, AppState>, sounds: bool) -> Reply<()> {
    change_settings(&state, |settings| settings.sounds = sounds)?;
    games::changed(&app);
    Ok(())
}

#[tauri::command]
pub fn set_discord(app: AppHandle, state: State<'_, AppState>, shown: bool) -> Reply<()> {
    change_settings(&state, |settings| settings.hide_activity = !shown)?;
    games::changed(&app);
    Ok(())
}

#[tauri::command]
pub fn set_notices(app: AppHandle, state: State<'_, AppState>, shown: bool) -> Reply<()> {
    change_settings(&state, |settings| settings.hide_notices = !shown)?;
    games::changed(&app);
    Ok(())
}

#[tauri::command]
pub fn set_bedrock(app: AppHandle, state: State<'_, AppState>, bedrock: Bedrock) -> Reply<()> {
    change_settings(&state, |settings| settings.bedrock = bedrock)?;
    games::changed(&app);
    Ok(())
}

#[tauri::command]
pub fn play_bedrock(app: AppHandle) {
    games::play_bedrock(&app);
}

#[tauri::command]
pub fn install_bedrock(app: AppHandle) {
    games::install_bedrock(&app);
}

/// Escolhe o executável ou a pasta do prefixo. `None` se for cancelado.
#[tauri::command(async)]
pub fn pick_bedrock(app: AppHandle, folder: bool) -> Option<String> {
    let dialog = app.dialog().file();
    let picked = if folder {
        dialog.blocking_pick_folder()
    } else {
        dialog
            .add_filter("Minecraft.Windows.exe", &["exe"])
            .blocking_pick_file()
    };
    picked.map(|path| path.to_string())
}

#[tauri::command(async)]
pub fn import_bedrock(app: AppHandle, state: State<'_, AppState>) -> Reply<Vec<Imported>> {
    let picked = app
        .dialog()
        .file()
        .add_filter("Pacotes e mundos", &["mcpack", "mcaddon", "mcworld"])
        .blocking_pick_files();
    let bedrock = state.bedrock();
    let _reservation = reserve(&app, games::BEDROCK)?;
    let mut done = Vec::new();
    for file in picked.into_iter().flatten() {
        let path = file.into_path().map_err(text)?;
        done.extend(bedrock.import(&path).map_err(text)?);
    }
    Ok(done)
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
    biome: Option<String>,
) -> Reply<String> {
    let config = state.config().map_err(text)?;
    let mut instance = state
        .instances
        .create(&name, &version, loader, &config)
        .map_err(text)?;
    instance.biome = biome;
    state.instances.save(&instance).map_err(text)?;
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
    let _reservation = reserve(&app, &id)?;
    let mut instance = state.instances.get(&id).map_err(text)?;
    instance.name = name.trim().to_owned();
    instance.memory_mb = memory_mb;
    instance.jvm_args = jvm_args;
    state.instances.save(&instance).map_err(text)?;
    shortcuts::refresh(&state.instances);
    Ok(())
}

fn reserve(app: &AppHandle, id: &str) -> Reply<Reservation> {
    Reservation::new(app, id).ok_or_else(|| "Feche o jogo antes de continuar.".to_owned())
}

/// Busca no Modrinth, limitada ao que serve na instância, se houver uma.
#[tauri::command]
pub async fn search(
    state: State<'_, AppState>,
    query: String,
    kind: ProjectType,
    instance: Option<String>,
    category: Option<String>,
    offset: u32,
) -> Reply<SearchPage> {
    let target = match instance {
        Some(id) => {
            let instance = state.instances.get(&id).map_err(text)?;
            Some(Target {
                minecraft: instance.version,
                loader: instance.loader,
            })
        }
        None => None,
    };
    state
        .content
        .api()
        .search(&query, kind, target.as_ref(), category.as_deref(), offset)
        .await
        .map_err(text)
}

#[derive(Serialize)]
pub struct InstanceContent {
    #[serde(flatten)]
    state: ContentState,
    can_undo: bool,
    /// Mods à espera de o jogo fechar.
    pending: Pending,
    /// Shader em uso.
    shader: Option<String>,
}

#[tauri::command]
pub fn content(state: State<'_, AppState>, id: String) -> Reply<InstanceContent> {
    Ok(InstanceContent {
        state: state.content.state(&id).map_err(text)?,
        can_undo: state.content.can_undo(&id).map_err(text)?,
        pending: state.content.pending(&id).map_err(text)?,
        shader: state.content.shader(&id).map_err(text)?,
    })
}

/// Nome, descrição e ícone dos itens que estão no Modrinth, pelo SHA-1.
#[tauri::command]
pub async fn content_details(
    state: State<'_, AppState>,
    id: String,
) -> Reply<HashMap<String, Details>> {
    let items = state.content.state(&id).map_err(text)?.items;
    let waiting = state.content.pending(&id).map_err(text)?.add;
    let hashes: Vec<String> = items
        .into_iter()
        .chain(waiting.into_iter().map(|queued| queued.item))
        .map(|item| item.sha1)
        .collect();
    state.content.api().details(&hashes).await.map_err(text)
}

#[tauri::command]
pub async fn add_content(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    project: String,
) -> Reply<()> {
    let _reservation = reserve(&app, &id)?;
    let send = games::reporter(&app, &id);
    state
        .content
        .add(&id, &project, &|p| send("content", p))
        .await
        .map_err(text)
}

#[tauri::command]
pub async fn remove_content(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    path: String,
) -> Reply<()> {
    let _reservation = reserve(&app, &id)?;
    state.content.remove(&id, &path).await.map_err(text)
}

/// Ativa ou desativa um mod sem removê-lo.
#[tauri::command]
pub async fn set_enabled(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    path: String,
    enabled: bool,
) -> Reply<()> {
    let _reservation = reserve(&app, &id)?;
    let changed = state.content.set_enabled(&id, &path, enabled).await;
    changed.map_err(text)
}

/// O mesmo com o jogo aberto; vale quando ele fechar.
#[tauri::command]
pub async fn switch_running(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    path: String,
    enabled: bool,
) -> Reply<()> {
    let _live = state.live.lock().await;
    while_running(&state, &id)?;
    let changed = state.content.switch_running(&id, &path, enabled);
    changed.map_err(text)?;
    games::changed(&app);
    Ok(())
}

fn while_running(state: &AppState, id: &str) -> Reply<()> {
    if state.games.any_running_id(id) {
        return Ok(());
    }
    Err("O jogo não está aberto.".into())
}

/// Instala com o jogo aberto; os mods esperam ele fechar.
#[tauri::command]
pub async fn add_running(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    project: String,
    title: String,
) -> Reply<Outcome> {
    let _live = state.live.lock().await;
    while_running(&state, &id)?;
    let send = games::reporter(&app, &id);
    let added = state
        .content
        .add_running(&id, &project, &|p| send("content", p))
        .await;
    // Quem fechou o painel durante o download fica sabendo pelo aviso.
    let outcome = match added {
        Ok(outcome) => outcome,
        Err(e) => {
            let detail = "Abra o painel para tentar novamente";
            notices::show_in_game(&app, format!("{title} não foi instalado"), detail);
            return Err(text(e));
        }
    };
    let detail = if outcome.queued {
        "Entra quando o jogo reiniciar"
    } else if outcome.reload_key.is_some() {
        "Recarregue os shaders do jogo para ativar"
    } else {
        "Já está na pasta do jogo"
    };
    notices::show_in_game(&app, format!("{title} foi baixado"), detail);
    games::changed(&app);
    Ok(outcome)
}

#[tauri::command]
pub async fn remove_running(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    path: String,
) -> Reply<()> {
    let _live = state.live.lock().await;
    while_running(&state, &id)?;
    state
        .content
        .remove_running(&id, &path)
        .await
        .map_err(text)?;
    games::changed(&app);
    Ok(())
}

#[tauri::command]
pub async fn use_shader(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    path: String,
) -> Reply<Outcome> {
    let _live = state.live.lock().await;
    let outcome = state.content.use_shader(&id, &path).map_err(text)?;
    games::changed(&app);
    Ok(outcome)
}

/// Fecha o jogo, aplica os mods e o abre no mesmo lugar.
#[tauri::command]
pub fn restart_game(state: State<'_, AppState>, id: String) -> Reply<()> {
    if state.games.restart(&id) {
        return Ok(());
    }
    Err("O jogo não está aberto.".into())
}

#[tauri::command]
pub async fn update_content(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    versions: Vec<String>,
) -> Reply<usize> {
    let _reservation = reserve(&app, &id)?;
    let send = games::reporter(&app, &id);
    state
        .content
        .update(&id, &versions, &|p| send("content", p))
        .await
        .map_err(text)
}

/// Atualizações disponíveis, com as novidades de cada uma.
#[tauri::command]
pub async fn content_updates(state: State<'_, AppState>, id: String) -> Reply<Vec<ContentUpdate>> {
    state.content.updates(&id).await.map_err(text)
}

#[tauri::command]
pub async fn performance_plan(state: State<'_, AppState>, id: String) -> Reply<Plan> {
    state.content.performance_plan(&id).await.map_err(text)
}

#[tauri::command]
pub async fn set_performance(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    level: Level,
) -> Reply<()> {
    let _reservation = reserve(&app, &id)?;
    let config = state.config().map_err(text)?;
    let send = games::reporter(&app, &id);
    state
        .content
        .set_performance(&id, level, &config, &|p| send("content", p))
        .await
        .map_err(text)
}

#[tauri::command(async)]
pub fn undo_content(app: AppHandle, state: State<'_, AppState>, id: String) -> Reply<()> {
    let _reservation = reserve(&app, &id)?;
    state.content.undo(&id).map_err(text)
}

/// Cria uma instância com o modpack. O progresso usa o ID do projeto.
#[tauri::command]
pub async fn install_pack(
    app: AppHandle,
    state: State<'_, AppState>,
    project: String,
    title: String,
) -> Reply<String> {
    let config = state.config().map_err(text)?;
    let send = games::reporter(&app, &project);
    let instance = state
        .content
        .create_from_pack(&project, None, &title, &config, &|p| send("content", p))
        .await
        .map_err(text)?;
    notices::show_in_game(&app, format!("{title} foi instalado"), "Pronto para jogar");
    games::changed(&app);
    Ok(instance.id)
}

/// Salva a instância em um arquivo para um amigo. `None` se for cancelado.
#[tauri::command]
pub async fn share_instance(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    configs: bool,
) -> Reply<Option<Shared>> {
    let instance = state.instances.get(&id).map_err(text)?;
    let dialog = app
        .dialog()
        .file()
        .set_file_name(format!("{}.mrpack", instance.name.replace('/', "-")))
        .add_filter("Modpack", &["mrpack"]);
    let picked = tauri::async_runtime::spawn_blocking(move || dialog.blocking_save_file());
    let Some(path) = picked.await.map_err(text)? else {
        return Ok(None);
    };
    let mut path = path.into_path().map_err(text)?;
    if path
        .extension()
        .is_none_or(|extension| extension != "mrpack")
    {
        path.as_mut_os_string().push(".mrpack");
    }
    let _reservation = reserve(&app, &id)?;
    let shared = state.content.export(&id, path, configs).await;
    shared.map(Some).map_err(text)
}

#[tauri::command]
pub fn close_overlay(app: AppHandle) {
    overlay::close(&app);
}

/// Troca o painel pela janela do launcher.
#[tauri::command]
pub async fn show_launcher(app: AppHandle) -> Reply<()> {
    window::show(&app).map_err(text)?;
    overlay::close(&app);
    Ok(())
}

/// Mede o espaço, depois de limpar o que nenhuma instância usa, se pedido.
async fn space(app: AppHandle, clean: bool) -> Reply<Usage> {
    let reserved = if clean {
        let state = app.state::<AppState>();
        let instances = state.instances.list().map_err(text)?;
        // Nenhum jogo pode abrir ou baixar arquivos no meio da limpeza.
        let all = instances.iter().map(|one| reserve(&app, &one.id));
        all.collect::<Reply<Vec<_>>>()?
    } else {
        Vec::new()
    };
    let work = tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let config_dir = app.path().app_config_dir().map_err(text)?;
        if clean {
            space::clean(&state.paths, &state.instances, &config_dir).map_err(text)?;
        }
        space::measure(&state.paths, &state.instances, &config_dir).map_err(text)
    });
    let usage = work.await.map_err(text)?;
    drop(reserved);
    usage
}

#[tauri::command]
pub async fn space_usage(app: AppHandle) -> Reply<Usage> {
    space(app, false).await
}

#[tauri::command]
pub async fn clean_space(app: AppHandle) -> Reply<Usage> {
    space(app, true).await
}

/// Usa a conexão que não revela o IP aos amigos.
#[tauri::command]
pub async fn set_hide_ip(state: State<'_, AppState>, hide: bool) -> Reply<()> {
    if state.games.any_running() {
        return Err("Feche o jogo antes de continuar.".into());
    }
    state.friends.hide_ip(hide).await.map_err(text)
}

#[tauri::command]
pub async fn set_friends(state: State<'_, AppState>, enabled: bool) -> Reply<()> {
    let done = if enabled {
        state.friends.enable().await
    } else {
        state.friends.disable().await
    };
    done.map_err(text)
}

#[tauri::command]
pub async fn add_friend(state: State<'_, AppState>, code: String) -> Reply<()> {
    state.friends.add(&code).await.map_err(text)
}

#[tauri::command]
pub async fn accept_friend(state: State<'_, AppState>, id: String) -> Reply<()> {
    state.friends.accept(&id).await.map_err(text)
}

#[tauri::command]
pub async fn remove_friend(state: State<'_, AppState>, id: String) -> Reply<()> {
    state.friends.remove(&id).await.map_err(text)
}

/// Com o que dá para entrar no mundo do amigo.
#[tauri::command]
pub async fn friend_entry(state: State<'_, AppState>, id: String) -> Reply<Entry> {
    let world = friend_world(&state, &id)?;
    let entry = state.content.entry(&state.friends, &id, world).await;
    entry.map_err(text)
}

fn friend_world(state: &AppState, id: &str) -> Reply<friends::World> {
    let friends = state.friends.view().friends.into_iter();
    friends
        .filter(|friend| friend.id == id)
        .find_map(|friend| friend.world)
        .ok_or_else(|| "O mundo do amigo foi fechado.".to_owned())
}

/// Copia os mods do amigo para uma instância. `approved` são os que a pessoa
/// aceitou receber do computador dele.
#[tauri::command]
pub async fn copy_friend(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    copied: Option<String>,
    approved: Vec<String>,
) -> Reply<String> {
    let world = friend_world(&state, &id)?;
    let _reservation = copied.map(|id| reserve(&app, &id)).transpose()?;
    let config = state.config().map_err(text)?;
    let send = games::reporter(&app, FRIEND);
    let instance = state
        .content
        .copy_friend(&state.friends, &id, &world, &approved, &config, &|p| {
            send("content", p)
        })
        .await
        .map_err(text)?;
    games::changed(&app);
    Ok(instance.id)
}

/// Identificador do progresso de uma cópia; nunca é uma instância.
const FRIEND: &str = "@friend";

/// Identificador do progresso de uma importação; nunca é uma instância.
const IMPORT: &str = "@import";

/// Cria uma instância com um arquivo que a pessoa escolhe.
#[tauri::command]
pub async fn import_instance(app: AppHandle, state: State<'_, AppState>) -> Reply<Option<String>> {
    let dialog = app.dialog().file().add_filter("Modpack", &["mrpack"]);
    let picked = tauri::async_runtime::spawn_blocking(move || dialog.blocking_pick_file());
    let Some(path) = picked.await.map_err(text)? else {
        return Ok(None);
    };
    let path = path.into_path().map_err(text)?;
    let config = state.config().map_err(text)?;
    let send = games::reporter(&app, IMPORT);
    let instance = state
        .content
        .import(path, &config, &|p| send("content", p))
        .await
        .map_err(text)?;
    games::changed(&app);
    Ok(Some(instance.id))
}

#[derive(Serialize)]
pub struct CodePreview {
    #[serde(flatten)]
    preview: Preview,
    /// É um convite, e a instância vai acompanhar as mudanças.
    shared: bool,
    /// Mods de fora do Modrinth, que viriam dos participantes.
    direct: Vec<friends::SharedFile>,
}

/// Mudanças que o modpack compartilhado já trouxe.
#[tauri::command(async)]
pub fn pack_changes(state: State<'_, AppState>, id: String) -> Reply<Vec<Changes>> {
    state.content.changes(&id).map_err(text)
}

/// As novidades desta versão não aparecem de novo.
#[tauri::command]
pub fn seen_news(app: AppHandle, state: State<'_, AppState>) -> Reply<()> {
    change_settings(&state, |settings| {
        settings.seen_version = Some(env!("CARGO_PKG_VERSION").to_owned());
    })?;
    games::changed(&app);
    Ok(())
}

#[derive(Serialize)]
pub struct Shortcut {
    command: Option<String>,
    in_menu: bool,
}

/// Atalho que abre direto uma instância, um mundo ou um servidor.
#[tauri::command(async)]
pub fn shortcut(target: shortcuts::Target) -> Shortcut {
    Shortcut {
        command: shortcuts::command(&target),
        in_menu: shortcuts::in_menu(&target),
    }
}

#[tauri::command(async)]
pub fn set_shortcut(state: State<'_, AppState>, target: shortcuts::Target, on: bool) -> Reply<()> {
    shortcuts::set(&state.instances, &target, on)
        .map_err(|e| format!("Não foi possível alterar o menu de aplicativos: {e}."))
}

/// Compartilha a instância, e cada mudança nela vai para quem participar.
#[tauri::command]
pub async fn share_pack(app: AppHandle, state: State<'_, AppState>, id: String) -> Reply<()> {
    if state.instances.get(&id).map_err(text)?.follows {
        return Err("Só quem criou o modpack compartilhado pode alterá-lo.".into());
    }
    state.friends.share(&id).await.map_err(text)?;
    let shared = state.content.publish(&state.friends, &id).await;
    if shared.is_err() {
        state.friends.leave(&id).map_err(text)?;
    }
    games::changed(&app);
    shared.map(drop).map_err(text)
}

/// Sai do modpack ou, para quem o criou, o encerra. A instância continua.
#[tauri::command]
pub async fn leave_pack(app: AppHandle, state: State<'_, AppState>, id: String) -> Reply<()> {
    if state.instances.get(&id).map_err(text)?.follows {
        let _reservation = reserve(&app, &id)?;
        let direct = state.friends.pack_files(&id);
        state.content.release(&id, &direct).await.map_err(text)?;
    }
    state.friends.leave(&id).map_err(text)?;
    games::changed(&app);
    Ok(())
}

/// Aceita mods de fora do Modrinth, pelo SHA-1 dos que a pessoa viu.
#[tauri::command]
pub fn approve_pack(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    hashes: Vec<String>,
) -> Reply<()> {
    state.friends.approve(&id, &hashes).map_err(text)?;
    games::changed(&app);
    Ok(())
}

/// Descreve a instância em um código de uma linha.
#[tauri::command]
pub async fn share_code(state: State<'_, AppState>, id: String) -> Reply<Code> {
    state.content.share_code(&id).await.map_err(text)
}

#[tauri::command]
pub async fn read_code(state: State<'_, AppState>, code: String) -> Reply<CodePreview> {
    let invited = match friends::is_invite(&code) {
        true => Some(state.friends.open_invite(&code).await.map_err(text)?),
        false => None,
    };
    let manifest = invited.map(|invited| invited.manifest);
    let code = manifest.as_ref().map_or(&code, |one| &one.code);
    let preview = state.content.read_code(code).await.map_err(text)?;
    Ok(CodePreview {
        preview,
        shared: manifest.is_some(),
        direct: manifest.map(|one| one.files).unwrap_or_default(),
    })
}

#[tauri::command]
pub async fn import_code(
    app: AppHandle,
    state: State<'_, AppState>,
    code: String,
    biome: String,
    approved: Vec<String>,
) -> Reply<String> {
    let config = state.config().map_err(text)?;
    let send = games::reporter(&app, IMPORT);
    let report = |progress| send("content", progress);
    let mut instance = if friends::is_invite(&code) {
        let invited = state.friends.open_invite(&code).await.map_err(text)?;
        state
            .content
            .join_shared(&state.friends, invited, &approved, &config, &report)
            .await
    } else {
        state.content.import_code(&code, &config, &report).await
    }
    .map_err(text)?;
    instance.biome = Some(biome);
    state.instances.save(&instance).map_err(text)?;
    games::changed(&app);
    Ok(instance.id)
}

#[tauri::command]
pub async fn duplicate_instance(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Reply<String> {
    let _reservation = reserve(&app, &id)?;
    let (instances, original) = (state.instances.clone(), id.clone());
    let copy = tauri::async_runtime::spawn_blocking(move || instances.duplicate(&original))
        .await
        .map_err(text)?
        .map_err(text)?;
    if copy.follows {
        // A cópia não recebe as mudanças do modpack compartilhado.
        let direct = state.friends.pack_files(&id);
        let released = state.content.release(&copy.id, &direct).await;
        released.map_err(text)?;
    }
    games::changed(&app);
    Ok(copy.id)
}

/// O que aconteceria com a instância em outra versão do Minecraft.
#[tauri::command]
pub async fn migration(
    state: State<'_, AppState>,
    id: String,
    minecraft: String,
) -> Reply<Migration> {
    let found = state.content.migration(&id, &minecraft).await;
    found.map_err(text)
}

/// Cria uma cópia em outra versão do Minecraft.
#[tauri::command]
pub async fn migrate_instance(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    minecraft: String,
    biome: String,
) -> Reply<String> {
    let _reservation = reserve(&app, &id)?;
    let send = games::reporter(&app, &id);
    let report = |progress| send("content", progress);
    let copy = state.content.migrate(&id, &minecraft, &report).await;
    let mut copy = copy.map_err(text)?;
    // A paisagem sorteada depende do ID, que é outro.
    copy.biome = Some(biome);
    state.instances.save(&copy).map_err(text)?;
    games::changed(&app);
    Ok(copy.id)
}

#[tauri::command]
pub async fn delete_instance(app: AppHandle, state: State<'_, AppState>, id: String) -> Reply<()> {
    let _reservation = reserve(&app, &id)?;
    let (instances, deleted) = (state.instances.clone(), id.clone());
    tauri::async_runtime::spawn_blocking(move || instances.delete(&deleted))
        .await
        .map_err(text)?
        .map_err(text)?;
    // Uma instância futura com o mesmo nome não herda o modpack.
    state.friends.leave(&id).map_err(text)?;
    shortcuts::refresh(&state.instances);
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

/// Mundos e servidores de uma instância ou, sem ela, os recentes de todas.
#[tauri::command]
pub async fn list_places(state: State<'_, AppState>, id: Option<String>) -> Reply<Vec<Place>> {
    let (instances, paths) = (state.instances.clone(), state.paths.clone());
    tauri::async_runtime::spawn_blocking(move || match id {
        Some(id) => Ok(places::of(&instances, &paths, &instances.get(&id)?)),
        None => places::recent(&instances, &paths, 4),
    })
    .await
    .map_err(text)?
    .map_err(text)
}

#[tauri::command]
pub async fn ping_server(address: String) -> Reply<Players> {
    places::ping(&address).await.map_err(text)
}

#[tauri::command(async)]
pub fn list_shots(state: State<'_, AppState>) -> Reply<Vec<Shot>> {
    screenshots::list(&state.instances).map_err(text)
}

#[tauri::command(async)]
pub fn delete_shot(state: State<'_, AppState>, id: String, file: String) -> Reply<()> {
    screenshots::delete(&state.paths, &state.instances, &id, &file).map_err(text)
}

/// Abre o print no visualizador de imagens do sistema.
#[tauri::command]
pub fn show_shot(state: State<'_, AppState>, id: String, file: String) -> Reply<()> {
    let path = screenshots::path(&state.instances, &id, &file).map_err(text)?;
    open(&path.to_string_lossy())
}

/// Troca o fundo da instância por um print dela ou, sem arquivo, pela paisagem.
#[tauri::command(async)]
pub fn set_background(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    file: Option<String>,
    biome: Option<String>,
) -> Reply<()> {
    let _reservation = reserve(&app, &id)?;
    if let Some(file) = file {
        return screenshots::set_background(&state.instances, &id, &file).map_err(text);
    }
    screenshots::clear_background(&state.instances, &id).map_err(text)?;
    let mut instance = state.instances.get(&id).map_err(text)?;
    instance.biome = biome;
    state.instances.save(&instance).map_err(text)
}

/// Aplica a correção de um dos problemas que derrubaram o jogo.
#[tauri::command]
pub async fn fix_problem(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    fix: Fix,
) -> Reply<()> {
    if fix == Fix::Search {
        games::search(&app, id);
        return Ok(());
    }
    {
        let _reservation = reserve(&app, &id)?;
        match &fix {
            Fix::Search => {}
            Fix::Disable { paths, .. } => {
                state.content.disable(&id, paths).await.map_err(text)?;
            }
            Fix::Install { project, .. } => {
                let send = games::reporter(&app, &id);
                state
                    .content
                    .add(&id, project, &|p| send("content", p))
                    .await
                    .map_err(text)?;
            }
            Fix::Remove { path, .. } => state.content.discard(&id, path).await.map_err(text)?,
            Fix::Memory { mb } => {
                let mut instance = state.instances.get(&id).map_err(text)?;
                instance.memory_mb = Some(*mb);
                state.instances.save(&instance).map_err(text)?;
            }
            Fix::Undo => state.content.undo(&id).map_err(text)?,
            Fix::ResetArgs => {
                let mut instance = state.instances.get(&id).map_err(text)?;
                instance.jvm_args.clear();
                state.instances.save(&instance).map_err(text)?;
            }
        }
        if state.games.solved(&id, &fix) {
            state.set_last_error(&id, None);
        }
    }
    games::changed(&app);
    Ok(())
}

#[tauri::command]
pub fn play(app: AppHandle, id: String, join: Option<Join>) {
    games::play(&app, id, join);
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

/// A skin guardada ou, com `refresh`, a atual.
#[tauri::command]
pub async fn read_skin(
    state: State<'_, AppState>,
    uuid: String,
    refresh: bool,
) -> Reply<Option<Skin>> {
    if refresh {
        state.skins.fetch(&uuid).await.map(Some).map_err(text)
    } else {
        state.skins.cached(&uuid).map_err(text)
    }
}

#[tauri::command(async)]
pub fn list_outfits(state: State<'_, AppState>) -> Reply<Vec<Outfit>> {
    state.wardrobe.list().map_err(text)
}

/// Guarda skins de arquivos escolhidos pela pessoa. Devolve a última.
#[tauri::command(async)]
pub fn pick_outfits(app: AppHandle, state: State<'_, AppState>) -> Reply<Option<String>> {
    let dialog = app.dialog().file().add_filter("Skins", &["png"]);
    let mut last = None;
    for file in dialog.blocking_pick_files().into_iter().flatten() {
        let path = file.into_path().map_err(text)?;
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        let png = std::fs::read(&path).map_err(text)?;
        last = Some(state.wardrobe.add(&png, &name, None).map_err(text)?);
    }
    Ok(last)
}

/// Guarda uma cópia da skin de outro jogador.
#[tauri::command]
pub async fn outfit_of_player(state: State<'_, AppState>, name: String) -> Reply<String> {
    let skin = state.skins.of_player(&name).await.map_err(text)?;
    let image = skin
        .skin
        .ok_or_else(|| format!("{} usa a skin padrão do jogo.", name.trim()))?;
    state
        .wardrobe
        .add_data(&image, &name, skin.slim)
        .map_err(text)
}

/// Guarda a skin que a conta usa agora.
#[tauri::command]
pub async fn keep_current_skin(
    state: State<'_, AppState>,
    uuid: String,
    name: String,
) -> Reply<String> {
    let skin = state.skins.fetch(&uuid).await.map_err(text)?;
    let image = skin.skin.ok_or("Esta conta usa a skin padrão do jogo.")?;
    state
        .wardrobe
        .add_data(&image, &name, skin.slim)
        .map_err(text)
}

#[tauri::command(async)]
pub fn set_outfit_slim(state: State<'_, AppState>, id: String, slim: bool) -> Reply<()> {
    state.wardrobe.set_slim(&id, slim).map_err(text)
}

#[tauri::command(async)]
pub fn remove_outfit(state: State<'_, AppState>, id: String) -> Reply<()> {
    state.wardrobe.remove(&id).map_err(text)
}

/// Aplica uma skin guardada na conta ativa.
#[tauri::command]
pub async fn wear_outfit(state: State<'_, AppState>, id: String) -> Reply<()> {
    let outfit = state.wardrobe.get(&id).map_err(text)?;
    let png = state.wardrobe.png(&id).map_err(text)?;
    let image = data_url(&png);
    let uuid = state
        .accounts
        .upload_skin(png, outfit.slim)
        .await
        .map_err(text)?;
    state.skins.replace(&uuid, image, outfit.slim).map_err(text)
}

#[derive(Serialize)]
pub struct CapeView {
    id: String,
    name: String,
    active: bool,
    image: String,
}

/// Capas que a conta ativa possui.
#[tauri::command]
pub async fn list_capes(state: State<'_, AppState>) -> Reply<Vec<CapeView>> {
    let mut capes = Vec::new();
    for cape in state.accounts.capes().await.map_err(text)? {
        if let Some(image) = state.skins.cape(&cape.url).await.map_err(text)? {
            capes.push(CapeView {
                active: cape.active(),
                id: cape.id,
                name: cape.alias,
                image,
            });
        }
    }
    Ok(capes)
}

/// Aplica uma capa na conta ativa ou, sem `id`, remove a atual.
#[tauri::command]
pub async fn wear_cape(
    state: State<'_, AppState>,
    id: Option<String>,
    image: Option<String>,
) -> Reply<()> {
    let uuid = state
        .accounts
        .wear_cape(id.as_deref())
        .await
        .map_err(text)?;
    state.skins.replace_cape(&uuid, image).map_err(text)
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
    if let (Some(started), Some(_)) = (STARTED.get(), std::env::var_os("TRI_BENCH")) {
        println!("ui_ready_ms={}", started.elapsed().as_millis());
    }
}

fn open(target: &str) -> Reply<()> {
    let mut child = outside::command("xdg-open")
        .arg(target)
        .spawn()
        .map_err(|e| format!("Não foi possível abrir {target}: {e}"))?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

pub fn total_memory_mb() -> u64 {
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

/// Procura uma versão nova agora e a instala.
#[tauri::command]
pub async fn check_update(app: AppHandle) -> Reply<()> {
    updates::check(&app).await.map_err(text)
}

/// Acrescenta o launcher ao menu de aplicativos do sistema.
#[tauri::command]
pub fn add_to_menu(app: AppHandle) -> Reply<()> {
    appimage::add_to_menu().map_err(|e| format!("Não foi possível adicionar ao menu: {e}."))?;
    games::changed(&app);
    Ok(())
}

/// Reabre o launcher, já na versão nova.
#[tauri::command]
pub fn restart(app: AppHandle, state: State<'_, AppState>) -> Reply<()> {
    if !state.games.status().is_empty() {
        return Err("Aguarde o término do jogo ou da instalação para reiniciar.".into());
    }
    app.request_restart();
    Ok(())
}

#[tauri::command]
pub fn open_release(updates: State<'_, Updates>) -> Reply<()> {
    if let Update::Available { page, .. } = updates.state() {
        open(&page)?;
    }
    Ok(())
}
