//! Instala, abre e acompanha os jogos.

use std::{
    collections::{HashMap, VecDeque},
    os::unix::process::ExitStatusExt,
    process::{ExitStatus, Stdio},
    sync::{Mutex, MutexGuard},
    time::{Duration, Instant, SystemTime},
};

use launcher_core::{
    Error, Result,
    bedrock::Engine,
    bedrock_engine::{Managed, Step, error_line},
    crash::{self, Exit, Fix, Problem},
    culprit, discord,
    download::{Check, Progress},
    friends,
    install::{Installed, Stage, install, manifest},
    instances::{Instance, Instances},
    launch::{Options, Session, launch},
    logs::LogParser,
    places::{self, Join},
};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, async_runtime::JoinHandle};
use tokio::{
    io::{AsyncBufReadExt, AsyncRead, BufReader},
    process::{Child, Command},
    sync::oneshot,
};

use crate::{
    AppState,
    commands::text,
    shared::{self, Shared},
    tray, window,
};

const LOG_LINES: usize = 1000;
/// Tempo para o jogo salvar o mundo antes de ser encerrado à força.
const SAVE_TIMEOUT: Duration = Duration::from_secs(45);

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Installing,
    Running,
}

struct Game {
    status: Status,
    stop: Option<oneshot::Sender<()>>,
    /// Onde a pessoa pediu para entrar ao abrir.
    join: Option<Join>,
    /// Onde ela está, pelo que o log diz.
    place: Option<Place>,
    /// Deve abrir de novo assim que fechar.
    restart: bool,
}

#[derive(Clone)]
enum Place {
    World,
    Server(String),
}

/// Por que um jogo não abriu ou fechou sozinho.
pub struct Failure {
    message: String,
    problems: Vec<Problem>,
}

impl<T: ToString> From<T> for Failure {
    fn from(message: T) -> Self {
        Self {
            message: text(message),
            problems: Vec::new(),
        }
    }
}

#[derive(Default)]
pub struct Games {
    active: Mutex<HashMap<String, Game>>,
    logs: Mutex<HashMap<String, VecDeque<String>>>,
    problems: Mutex<HashMap<String, Vec<Problem>>>,
}

#[derive(Clone, Serialize)]
struct ProgressEvent<'a> {
    id: &'a str,
    stage: &'static str,
    done: u64,
    total: u64,
    bytes: u64,
}

#[derive(Clone, Serialize)]
struct LogEvent<'a> {
    id: &'a str,
    lines: &'a [String],
}

#[derive(Clone, Serialize)]
struct GameEvent<'a> {
    id: &'a str,
    /// Mensagem quando o jogo não abriu ou fechou com erro.
    error: Option<String>,
}

impl Games {
    fn active(&self) -> MutexGuard<'_, HashMap<String, Game>> {
        self.active.lock().unwrap()
    }

    pub fn status(&self) -> HashMap<String, Status> {
        self.active()
            .iter()
            .map(|(id, game)| (id.clone(), game.status))
            .collect()
    }

    pub fn any_running(&self) -> bool {
        self.active()
            .values()
            .any(|game| game.status == Status::Running)
    }

    pub fn stop(&self, id: &str) {
        if let Some(stop) = self.active().get_mut(id).and_then(|game| game.stop.take()) {
            let _ = stop.send(());
        }
    }

    /// Fecha o jogo e o abre de novo no mesmo lugar.
    pub fn restart(&self, id: &str) -> bool {
        let mut active = self.active();
        let Some(game) = active.get_mut(id) else {
            return false;
        };
        if game.status != Status::Running || game.stop.is_none() {
            return false;
        }
        game.restart = true;
        game.stop.take().is_some_and(|stop| stop.send(()).is_ok())
    }

    /// Anota onde a pessoa está, para um reinício voltar ao mesmo lugar.
    fn follow(&self, id: &str, line: &str) {
        let place = if let Some(address) = places::joining(line) {
            Some(Place::Server(address))
        } else if places::opening_world(line) {
            Some(Place::World)
        } else if friends::world_closed(line) {
            None
        } else {
            return;
        };
        if let Some(game) = self.active().get_mut(id)
            // Ao reiniciar, o mundo fecha porque o jogo está fechando.
            && !game.restart
        {
            game.place = place;
        }
    }

    pub fn problems(&self) -> HashMap<String, Vec<Problem>> {
        self.problems.lock().unwrap().clone()
    }

    /// Esquece os problemas que a correção resolve. Devolve se não sobrou nenhum.
    pub fn solved(&self, id: &str, fix: &Fix) -> bool {
        let mut all = self.problems.lock().unwrap();
        let Some(list) = all.get_mut(id) else {
            return false;
        };
        list.retain(|problem| !problem.fixes.contains(fix));
        let done = list.is_empty();
        if done {
            all.remove(id);
        }
        done
    }

    pub fn log(&self, id: &str) -> Vec<String> {
        let logs = self.logs.lock().unwrap();
        logs.get(id)
            .map(|lines| lines.iter().cloned().collect())
            .unwrap_or_default()
    }

    /// Reserva a instância; devolve `None` se ela já estiver em uso.
    fn begin(&self, id: &str) -> Option<oneshot::Receiver<()>> {
        let mut active = self.active();
        if active.contains_key(id) {
            return None;
        }
        let (stop, stopped) = oneshot::channel();
        active.insert(
            id.to_owned(),
            Game {
                status: Status::Installing,
                stop: Some(stop),
                join: None,
                place: None,
                restart: false,
            },
        );
        self.logs.lock().unwrap().remove(id);
        Some(stopped)
    }
}

/// Reserva a instância enquanto existir, para o jogo não abrir no meio de uma
/// mudança nos arquivos dela.
pub struct Reservation {
    app: AppHandle,
    id: String,
}

impl Reservation {
    pub fn new(app: &AppHandle, id: &str) -> Option<Self> {
        app.state::<AppState>().games.begin(id)?;
        changed(app);
        Some(Self {
            app: app.clone(),
            id: id.to_owned(),
        })
    }
}

impl Drop for Reservation {
    fn drop(&mut self) {
        self.app.state::<AppState>().games.active().remove(&self.id);
        changed(&self.app);
    }
}

/// Repassa o progresso à interface, no máximo dez vezes por segundo.
pub fn reporter(app: &AppHandle, id: &str) -> impl Fn(&'static str, Progress) + Sync + Send {
    let (app, id) = (app.clone(), id.to_owned());
    let last = Mutex::new((Instant::now() - Duration::from_secs(1), ""));
    move |stage, progress| {
        let mut last = last.lock().unwrap();
        let finished = progress.done_files == progress.total_files;
        if last.0.elapsed() < Duration::from_millis(100) && last.1 == stage && !finished {
            return;
        }
        *last = (Instant::now(), stage);
        let _ = app.emit(
            "progress",
            ProgressEvent {
                id: &id,
                stage,
                done: progress.done_files,
                total: progress.total_files,
                bytes: progress.done_bytes,
            },
        );
    }
}

/// Avisa a interface de que a lista ou o estado dos jogos mudou.
pub fn changed(app: &AppHandle) {
    if let Some(shared) = app.try_state::<Shared>() {
        shared.wake();
    }
    let _ = app.emit("changed", ());
}

pub fn play(app: &AppHandle, id: String, join: Option<Join>) {
    run(app, id, |app, id, stop| async move {
        let state = app.state::<AppState>();
        if let Some(game) = state.games.active().get_mut(&id) {
            game.join.clone_from(&join);
        }
        let session = session(&state).await?;
        // O launcher pode ter sido encerrado antes do jogo.
        state.apply_pending(&id).await?;
        shared::catch_up(&app, &id).await;
        let mut instance = state.instances.get(&id)?;
        let installed = prepare(&app, &instance).await?;
        let config = state.config()?;
        state
            .instances
            .first_run(&mut instance, &installed, &config)?;
        // O túnel dura até o jogo fechar.
        let (join, _tunnel) = match join {
            Some(Join::Friend(friend)) => {
                let tunnel = state.friends.join(&friend).await?;
                let address = format!("127.0.0.1:{}", tunnel.port);
                (Some(Join::Server(address)), Some(tunnel))
            }
            join => (join, None),
        };
        let failure = play_installed(&app, &instance, &installed, &session, join, stop).await?;
        state.apply_pending(&id).await?;
        Ok(failure)
    });
}

/// Procura o mod que impede o jogo de abrir.
pub fn search(app: &AppHandle, id: String) {
    run(app, id, |app, id, _stop| async move {
        let state = app.state::<AppState>();
        let session = session(&state).await?;
        let instance = state.instances.get(&id)?;
        let installed = prepare(&app, &instance).await?;
        let send = reporter(&app, &id);
        let report = culprit::investigate(
            &state.content,
            &instance,
            &installed,
            &state.paths,
            &session,
            &options(&state, &instance, None)?,
            &|progress| send("search", progress),
        )
        .await?;
        Ok(Some(Failure {
            message: report.message,
            problems: report.problems,
        }))
    });
}

pub fn apply_config(app: &AppHandle, id: String) {
    run(app, id, |app, id, _stop| async move {
        let state = app.state::<AppState>();
        let mut instance = state.instances.get(&id)?;
        let installed = prepare(&app, &instance).await?;
        let config = state.config()?;
        state
            .instances
            .apply_config(&mut instance, &installed, &config)?;
        Ok(None)
    });
}

/// Executa um trabalho exclusivo da instância. Cancelar durante o preparo
/// descarta o trabalho; os downloads continuam de onde pararam depois.
fn run<F, Fut>(app: &AppHandle, id: String, work: F)
where
    F: FnOnce(AppHandle, String, oneshot::Receiver<()>) -> Fut + Send + 'static,
    Fut: Future<Output = Result<Option<Failure>>> + Send + 'static,
{
    let Some(mut stopped) = app.state::<AppState>().games.begin(&id) else {
        return;
    };
    changed(app);
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let (stop_game, game_stopped) = oneshot::channel();
        let work = work(app.clone(), id.clone(), game_stopped);
        tokio::pin!(work);
        let result = tokio::select! {
            result = &mut work => result,
            _ = &mut stopped => {
                if app.state::<AppState>().games.any_running_id(&id) {
                    let _ = stop_game.send(());
                    work.await
                } else {
                    Ok(None)
                }
            }
        };
        let game = app.state::<AppState>().games.active().remove(&id);
        if let Some(game) = game.filter(|game| game.restart)
            && matches!(result, Ok(None))
        {
            let join = game.resume(&app.state::<AppState>().instances, &id);
            return play(&app, id, join);
        }
        // A janela é destruída durante o jogo e volta quando ele fecha.
        if app.get_webview_window("main").is_none()
            && let Err(e) = window::show(&app)
        {
            eprintln!("não foi possível reabrir a janela: {e}");
        }
        let failure = result.unwrap_or_else(|e| Some(e.into()));
        let (error, problems) = failure
            .map(|failure| (failure.message, failure.problems))
            .unzip();
        {
            let state = app.state::<AppState>();
            let mut all = state.games.problems.lock().unwrap();
            match problems.filter(|list: &Vec<Problem>| !list.is_empty()) {
                Some(list) => all.insert(id.clone(), list),
                None => all.remove(&id),
            };
        }
        app.state::<AppState>().set_last_error(&id, error.clone());
        let _ = app.emit("game", GameEvent { id: &id, error });
        changed(&app);
    });
}

impl Game {
    fn resume(self, instances: &Instances, id: &str) -> Option<Join> {
        match self.place? {
            Place::World => places::last_world(instances, id),
            // O mundo de um amigo aparece como um servidor neste computador.
            Place::Server(address) => match self.join {
                Some(Join::Friend(friend)) if address.starts_with("127.0.0.1:") => {
                    Some(Join::Friend(friend))
                }
                _ => Some(Join::Server(address)),
            },
        }
    }
}

impl Games {
    pub fn any_running_id(&self, id: &str) -> bool {
        self.active()
            .get(id)
            .is_some_and(|game| game.status == Status::Running)
    }
}

async fn session(state: &AppState) -> Result<Session> {
    // Só em builds de desenvolvimento: abre o modo demo, sem conta.
    if demo() {
        return Ok(Session {
            username: "Demo".into(),
            uuid: "0".repeat(32),
            access_token: "demo".into(),
            xuid: String::new(),
        });
    }
    state.accounts.session().await?.ok_or(Error::SessionExpired)
}

pub fn demo() -> bool {
    cfg!(debug_assertions) && std::env::var_os("TRI_DEMO").is_some()
}

async fn prepare(app: &AppHandle, instance: &Instance) -> Result<Installed> {
    let state = app.state::<AppState>();
    let list = manifest(&state.downloader, &state.paths).await?;
    let entry = list
        .versions
        .iter()
        .find(|version| version.id == instance.version)
        .ok_or_else(|| Error::UnknownVersion(instance.version.clone()))?;
    let send = reporter(app, &instance.id);
    let report = |stage: Stage, progress: Progress| {
        let stage = match stage {
            Stage::Java => "java",
            Stage::Game => "game",
            Stage::Loader => "loader",
            Stage::Assets => "assets",
        };
        send(stage, progress);
    };
    install(
        &state.downloader,
        &state.paths,
        entry,
        instance.loader.as_ref(),
        Check::Size,
        &report,
    )
    .await
}

async fn play_installed(
    app: &AppHandle,
    instance: &Instance,
    installed: &Installed,
    session: &Session,
    join: Option<Join>,
    stop: oneshot::Receiver<()>,
) -> Result<Option<Failure>> {
    let state = app.state::<AppState>();
    let id = &instance.id;
    let options = options(&state, instance, join)?;
    let detail = match &instance.loader {
        Some(loader) => format!("Minecraft {} com {}", instance.version, loader.kind.name()),
        None => format!("Minecraft {}", instance.version),
    };
    let (started, clock) = (SystemTime::now(), Instant::now());
    let child = launch(installed, &state.paths, session, &options).await?;
    state.instances.mark_played(id)?;
    let ended = watch(app, id, (&instance.name, &detail), child, stop, || {
        LogParser::new(session)
    })
    .await;
    state.friends.unhost(id).await;
    // Não conta o tempo com o computador suspenso.
    state.instances.add_played(id, clock.elapsed())?;
    let Some(status) = ended else {
        return Ok(None);
    };
    let status = match status {
        Ok(status) => status,
        Err(e) => return Ok(Some(e.into())),
    };
    let output = state.games.log(id);
    let mut problems = crash::diagnose(
        &state.content,
        instance,
        &options.game_dir,
        &output,
        Exit {
            success: status.success(),
            signal: status.signal(),
        },
        started,
        crate::commands::total_memory_mb() as u32,
    )
    .await;
    let failed = !status.success() || !problems.is_empty();
    let opened = crash::opened(&output, &options.game_dir, started);
    match state.content.on_trial(id)? {
        Some(_) if !failed => {
            // Fechar durante o carregamento não prova que o jogo abre.
            if opened {
                state.content.settle(id)?;
            }
        }
        // Com o processo encerrado sem erro, o loader parou na tela dele.
        Some(_)
            if (!opened || status.success()) && !problems.iter().any(|problem| problem.outside) =>
        {
            state.content.undo(id)?;
            return Ok(Some(restored(problems.first())));
        }
        // Um mundo já aberto em um Minecraft mais novo não volta para o antigo.
        Some(version) if version == instance.version => {
            if problems.is_empty() {
                problems.push(unknown());
            }
            problems[0].fixes.insert(0, Fix::Undo);
        }
        _ => {}
    }
    if failed && !opened && problems.iter().all(|problem| problem.fixes.is_empty()) {
        offer_search(&options, &mut problems);
    }
    Ok(if let Some(first) = problems.first() {
        Some(Failure {
            message: first.text.clone(),
            problems,
        })
    } else if status.success() {
        None
    } else {
        Some(GENERIC.into())
    })
}

fn options(state: &AppState, instance: &Instance, join: Option<Join>) -> Result<Options> {
    Ok(Options {
        game_dir: state.instances.game_dir(&instance.id)?,
        memory_mb: instance.memory_mb,
        jvm_args: instance.jvm_args.clone(),
        demo: demo(),
        join,
    })
}

fn unknown() -> Problem {
    Problem {
        text: GENERIC.to_owned(),
        fixes: Vec::new(),
        outside: false,
    }
}

/// Quando o log não aponta uma correção, oferece testar com menos mods.
fn offer_search(options: &Options, problems: &mut Vec<Problem>) {
    if problems.iter().any(|problem| problem.outside)
        || crash::mod_ids(&options.game_dir).is_empty()
    {
        return;
    }
    if problems.is_empty() {
        problems.push(unknown());
    }
    problems[0].fixes.push(Fix::Search);
}

/// Aviso de que a mudança que impedia o jogo de abrir foi desfeita.
fn restored(cause: Option<&Problem>) -> Failure {
    let mut message =
        "O jogo não abriu após a última alteração, e a versão anterior da instância foi restaurada."
            .to_owned();
    if let Some(cause) = cause {
        message.push_str(" Motivo: ");
        message.push_str(&cause.text);
    }
    Failure {
        message,
        problems: Vec::new(),
    }
}

/// Identificador do Bedrock entre os jogos; o `@` nunca aparece em instâncias.
pub const BEDROCK: &str = "@bedrock";

pub fn play_bedrock(app: &AppHandle) {
    run(app, BEDROCK.to_owned(), |app, id, stop| async move {
        let state = app.state::<AppState>();
        let child = state.bedrock().launch(&state.managed)?;
        let ended = watch(
            &app,
            &id,
            ("Bedrock", "Bedrock Edition"),
            child,
            stop,
            LogParser::plain,
        )
        .await;
        Ok(match ended {
            None => None,
            Some(Ok(status)) if status.success() => None,
            Some(Ok(_)) => Some(GENERIC.into()),
            Some(Err(e)) => Some(e.into()),
        })
    });
}

/// Instala ou atualiza o Bedrock: motor, login na Microsoft e jogo.
pub fn install_bedrock(app: &AppHandle) {
    run(app, BEDROCK.to_owned(), |app, id, _stop| async move {
        let state = app.state::<AppState>();
        let send = reporter(&app, &id);
        state
            .managed
            .fetch(&state.downloader, &|p| send("engine", p))
            .await?;
        for step in [Step::Login, Step::Setup] {
            let mut child = state.managed.run(step)?;
            let _group = ProcessGroup(child.id());
            let output = child
                .stdout
                .take()
                .map(|s| pump(&app, &id, LogParser::plain(), s));
            let errors = child
                .stderr
                .take()
                .map(|s| pump(&app, &id, LogParser::plain(), s));
            let status = loop {
                tokio::select! {
                    status = child.wait() => break status,
                    () = tokio::time::sleep(Duration::from_secs(2)) => {
                        let managed = state.managed.clone();
                        let size = tokio::task::spawn_blocking(move || managed.size());
                        send("bedrock", Progress {
                            done_bytes: size.await.unwrap_or_default(),
                            ..Progress::default()
                        });
                    }
                }
            };
            for task in [output, errors].into_iter().flatten() {
                let _ = tokio::time::timeout(Duration::from_secs(2), task).await;
            }
            if !status.is_ok_and(|status| status.success()) {
                let log = state.games.log(&id);
                let reason = log.iter().rev().find_map(|line| error_line(line));
                return Ok(Some(
                    reason
                        .unwrap_or("A instalação foi interrompida por um erro desconhecido.")
                        .into(),
                ));
            }
        }
        Ok(None)
    });
}

/// Encerra os processos da instalação quando ela é cancelada.
struct ProcessGroup(Option<u32>);

impl Drop for ProcessGroup {
    fn drop(&mut self) {
        if let Some(pid) = self.0 {
            let _ = std::process::Command::new("kill")
                .args(["-TERM", "--", &format!("-{pid}")])
                .stderr(Stdio::null())
                .status();
        }
    }
}

const GENERIC: &str = "O jogo foi encerrado por um erro. Consulte o log para mais detalhes.";

/// ID público do aplicativo no Discord; sem ele, a atividade não existe.
pub fn discord_app() -> Option<&'static str> {
    option_env!("TRI_DISCORD_ID").filter(|id| !id.is_empty())
}

/// Tarefa que mostra o jogo no Discord até ser interrompida.
fn show_activity(app: &AppHandle, title: &str, detail: &str) -> Option<JoinHandle<()>> {
    let hidden = app
        .state::<AppState>()
        .settings
        .lock()
        .unwrap()
        .hide_activity;
    let id = discord_app().filter(|_| !hidden)?;
    let started = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
    let activity = discord::Activity {
        title: title.to_owned(),
        detail: detail.to_owned(),
        started: started.unwrap_or_default().as_secs(),
    };
    Some(tauri::async_runtime::spawn(async move {
        discord::show(id, &activity).await;
    }))
}

/// Acompanha o jogo até ele fechar. Devolve `None` se a pessoa mandou fechar.
async fn watch(
    app: &AppHandle,
    id: &str,
    (name, detail): (&str, &str),
    mut child: Child,
    stop: oneshot::Receiver<()>,
    parser: impl Fn() -> LogParser,
) -> Option<std::io::Result<ExitStatus>> {
    let state = app.state::<AppState>();
    if let Some(game) = state.games.active().get_mut(id) {
        game.status = Status::Running;
    }
    changed(app);
    window::hide(app);
    let output = child.stdout.take().map(|s| pump(app, id, parser(), s));
    let errors = child.stderr.take().map(|s| pump(app, id, parser(), s));
    let tray = tray::show(app, id, name).await;
    let activity = show_activity(app, name, detail);

    let mut stopped_by_user = false;
    let status = tokio::select! {
        status = child.wait() => status,
        _ = stop => {
            stopped_by_user = true;
            if id == BEDROCK && state.bedrock().engine == Engine::Managed {
                close_managed(&state.managed, &mut child).await;
            }
            terminate(&mut child, id == BEDROCK).await
        }
    };
    if let Some(activity) = activity {
        activity.abort();
    }
    if let Some(tray) = tray {
        tray.shutdown().await;
    }
    for task in [output, errors].into_iter().flatten() {
        // Processos filhos do jogo podem manter a saída aberta.
        let _ = tokio::time::timeout(Duration::from_secs(2), task).await;
    }
    (!stopped_by_user).then_some(status)
}

/// Pede para o Bedrock fechar por conta própria, para não perder o mundo.
async fn close_managed(managed: &Managed, child: &mut Child) {
    let asked = async {
        if let Ok(mut close) = managed.run(Step::Close) {
            let _ = close.wait().await;
        }
        let _ = child.wait().await;
    };
    let _ = tokio::time::timeout(Duration::from_secs(45), asked).await;
}

/// Fecha o jogo. O Bedrock tem um grupo de processos próprio, com os do Wine.
async fn terminate(child: &mut Child, group: bool) -> std::io::Result<ExitStatus> {
    if let (true, Some(pid)) = (group, child.id()) {
        for signal in ["-TERM", "-KILL"] {
            let _ = Command::new("kill")
                .args([signal, "--", &format!("-{pid}")])
                .status()
                .await;
            if let Ok(status) = tokio::time::timeout(Duration::from_secs(5), child.wait()).await {
                return status;
            }
        }
    }
    // Com este sinal, o Minecraft salva o mundo antes de sair.
    if let Some(pid) = child.id().filter(|_| !group) {
        let _ = Command::new("kill")
            .args(["-TERM", &pid.to_string()])
            .status()
            .await;
        if let Ok(status) = tokio::time::timeout(SAVE_TIMEOUT, child.wait()).await {
            return status;
        }
    }
    let _ = child.start_kill();
    child.wait().await
}

/// Conta aos amigos quando um mundo abre para LAN ou fecha.
fn follow_world(app: &AppHandle, id: &str, line: &str) {
    let port = friends::lan_port(line);
    if port.is_none() && !friends::world_closed(line) || !app.state::<AppState>().friends.enabled()
    {
        return;
    }
    let (app, id) = (app.clone(), id.to_owned());
    tauri::async_runtime::spawn(async move {
        let state = app.state::<AppState>();
        let Some(port) = port else {
            return state.friends.unhost(&id).await;
        };
        match state.content.hosted(&id, port).await {
            // O jogo pode ter fechado enquanto os mods eram lidos.
            Ok(hosted) if state.games.any_running_id(&id) => state.friends.host(hosted).await,
            Ok(_) => {}
            Err(e) => eprintln!("não foi possível mostrar o mundo aos amigos: {e}"),
        }
    });
}

fn pump(
    app: &AppHandle,
    id: &str,
    mut parser: LogParser,
    stream: impl AsyncRead + Send + Unpin + 'static,
) -> tauri::async_runtime::JoinHandle<()> {
    let app = app.clone();
    let id = id.to_owned();
    tauri::async_runtime::spawn(async move {
        let mut reader = BufReader::new(stream);
        let mut raw = Vec::new();
        while reader
            .read_until(b'\n', &mut raw)
            .await
            .is_ok_and(|n| n > 0)
        {
            let lines = parser.push(String::from_utf8_lossy(&raw).trim_end());
            raw.clear();
            if lines.is_empty() {
                continue;
            }
            {
                let state = app.state::<AppState>();
                if let Some(address) = lines.iter().rev().find_map(|line| places::joining(line))
                    && let Err(e) = places::mark_joined(&state.instances, &id, &address)
                {
                    eprintln!("não foi possível anotar o servidor: {e}");
                }
                for line in &lines {
                    state.games.follow(&id, line);
                    follow_world(&app, &id, line);
                }
                let mut logs = state.games.logs.lock().unwrap();
                let log = logs.entry(id.clone()).or_default();
                log.extend(lines.iter().cloned());
                let extra = log.len().saturating_sub(LOG_LINES);
                log.drain(..extra);
            }
            let _ = app.emit(
                "log",
                LogEvent {
                    id: &id,
                    lines: &lines,
                },
            );
        }
    })
}
