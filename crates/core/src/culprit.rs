//! Descobre qual mod impede o jogo de abrir quando o log não diz: abre o jogo
//! várias vezes, com menos mods a cada uma, em uma pasta à parte.

use std::{
    collections::{BTreeSet, HashMap, HashSet},
    fs,
    io::{Cursor, Read, Seek},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant, SystemTime},
};

use tokio::{
    io::{AsyncBufReadExt, AsyncRead, BufReader},
    process::Child,
};

use crate::{
    config,
    content::Content,
    crash::{self, Fix, Problem},
    download::Progress,
    error::{IoContext, Result},
    install::{Installed, blocking, link_or_copy},
    instances::Instance,
    launch::{Options, Session, launch},
    logs::LogParser,
    paths::Paths,
};

/// Quantos culpados independentes procurar antes de desistir.
const MAX_FOUND: usize = 4;
/// Depois de chegar ao menu, o jogo ainda precisa ficar aberto este tempo.
const STEADY: Duration = Duration::from_secs(8);
/// Sem nada novo no log por este tempo, o jogo travou.
const SILENCE: Duration = Duration::from_secs(180);
/// Pastas que não influenciam a abertura e podem ser enormes.
const LEFT_OUT: [&str; 12] = [
    "saves",
    "logs",
    "crash-reports",
    "screenshots",
    "backups",
    "mods",
    "journeymap",
    "xaero",
    "XaeroWorldMap",
    "Distant_Horizons_server_data",
    ".bobby",
    ".fabric",
];

#[derive(Debug, Clone, Default)]
struct Mod {
    path: String,
    title: String,
    /// Os próprios e os dos mods embutidos no arquivo.
    ids: HashSet<String>,
    needs: HashSet<String>,
    from_pack: bool,
    /// Colocado na pasta pela pessoa, sem o launcher.
    loose: bool,
}

enum Probe {
    Opened,
    Failed,
    /// Faltou `.1` para `.0`, pelo que o log diz.
    Needs(Vec<(String, String)>),
}

#[derive(Debug, PartialEq, Eq)]
enum Verdict {
    /// Abriu com todos os mods.
    Fine,
    /// Não abre nem sem mods.
    NotMods,
    Found {
        /// Cada grupo só falha com todos os seus mods juntos.
        groups: Vec<BTreeSet<usize>>,
        /// Sem eles, o jogo abre.
        solved: bool,
    },
}

/// Falta testar o jogo só com estes mods.
struct Untested(BTreeSet<usize>);

type Known<T> = std::result::Result<T, Untested>;

/// Busca sem estado próprio: refaz o caminho com o que já foi testado e para
/// no primeiro teste que falta.
struct Search<'a> {
    mods: &'a [Mod],
    /// De quais mods cada um precisa.
    needs: Vec<BTreeSet<usize>>,
    /// Se o jogo falhou com cada conjunto.
    tested: HashMap<BTreeSet<usize>, bool>,
}

impl<'a> Search<'a> {
    fn new(mods: &'a [Mod]) -> Self {
        let needs = mods
            .iter()
            .map(|one| {
                one.needs
                    .iter()
                    .filter(|id| !one.ids.contains(*id))
                    .filter_map(|id| mods.iter().position(|other| other.ids.contains(id)))
                    .collect()
            })
            .collect();
        Self {
            mods,
            needs,
            tested: HashMap::new(),
        }
    }

    fn find(&self, id: &str) -> Option<usize> {
        self.mods
            .iter()
            .position(|one| one.ids.contains(id) || one.title == id)
    }

    /// Os mods e tudo de que eles precisam.
    fn with_needs(&self, wanted: &BTreeSet<usize>) -> BTreeSet<usize> {
        let mut all = wanted.clone();
        let mut left: Vec<usize> = wanted.iter().copied().collect();
        while let Some(one) = left.pop() {
            left.extend(self.needs[one].iter().filter(|need| all.insert(**need)));
        }
        all
    }

    /// Os que deixam de funcionar sem `one`, com ele.
    fn dependents(&self, one: usize) -> BTreeSet<usize> {
        (0..self.mods.len())
            .filter(|other| self.with_needs(&[*other].into()).contains(&one))
            .collect()
    }

    /// Cada mod depois daqueles de que precisa.
    fn order(&self) -> Vec<usize> {
        let mut order: Vec<usize> = (0..self.mods.len()).collect();
        order.sort_by_cached_key(|one| (self.with_needs(&[*one].into()).len(), *one));
        order
    }

    fn learn(&mut self, set: BTreeSet<usize>, probe: Probe) {
        if let Probe::Needs(pairs) = &probe {
            let mut learned = false;
            for (by, id) in pairs {
                if let (Some(by), Some(need)) = (self.find(by), self.find(id))
                    && by != need
                    && !set.contains(&need)
                {
                    learned |= self.needs[by].insert(need);
                }
            }
            // Uma dependência que os arquivos não declaram: o conjunto não
            // valia como teste.
            if learned {
                return;
            }
        }
        self.tested.insert(set, !matches!(probe, Probe::Opened));
    }

    fn fails(&self, wanted: &BTreeSet<usize>) -> Known<bool> {
        let set = self.with_needs(wanted);
        self.tested.get(&set).copied().ok_or(Untested(set))
    }

    /// O menor grupo de `pool` que ainda falha.
    fn smallest(&self, pool: &BTreeSet<usize>) -> Known<BTreeSet<usize>> {
        let mut left = self.order();
        left.retain(|one| pool.contains(one));
        let mut group = BTreeSet::new();
        while !left.is_empty() {
            if !group.is_empty() && self.fails(&group)? {
                break;
            }
            // Com os `high` primeiros falha; com os `low` primeiros, abre.
            let (mut low, mut high) = (0, left.len());
            while high - low > 1 {
                let middle = usize::midpoint(low, high);
                let wanted = left[..middle].iter().chain(&group).copied().collect();
                if self.fails(&wanted)? {
                    high = middle;
                } else {
                    low = middle;
                }
            }
            group.insert(left[high - 1]);
            left.truncate(high - 1);
        }
        Ok(group)
    }

    fn verdict(&self) -> Known<Verdict> {
        let mut pool: BTreeSet<usize> = (0..self.mods.len()).collect();
        if !self.fails(&pool)? {
            return Ok(Verdict::Fine);
        }
        if self.fails(&BTreeSet::new())? {
            return Ok(Verdict::NotMods);
        }
        let mut groups = Vec::new();
        loop {
            let group = self.smallest(&pool)?;
            for one in self.dependents(self.suspect(&group)) {
                pool.remove(&one);
            }
            groups.push(group);
            let solved = !self.fails(&pool)?;
            if solved || groups.len() == MAX_FOUND {
                return Ok(Verdict::Found { groups, solved });
            }
        }
    }

    /// Qual do grupo desativar: de preferência um que não seja do modpack e de
    /// que poucos precisem.
    fn suspect(&self, group: &BTreeSet<usize>) -> usize {
        *group
            .iter()
            .min_by_key(|one| (self.mods[**one].from_pack, self.dependents(**one).len()))
            .expect("todo grupo tem um mod")
    }
}

/// O que a busca concluiu.
pub struct Report {
    pub message: String,
    pub problems: Vec<Problem>,
}

/// Procura o mod que impede o jogo de abrir. A instância não muda: os testes
/// usam uma cópia, sem os mundos.
pub async fn investigate(
    content: &Content,
    instance: &Instance,
    installed: &Installed,
    paths: &Paths,
    session: &Session,
    options: &Options,
    report: &(dyn Fn(Progress) + Sync + Send),
) -> Result<Report> {
    let place = Place(content.instances().dir(&instance.id)?.join("search"));
    let source = options.game_dir.clone();
    let items = content.state(&instance.id)?.items;
    let game_dir = place.0.clone();
    let mods = blocking(move || {
        let mut mods = read_mods(&source.join("mods"))?;
        for one in &mut mods {
            match items.iter().find(|item| item.path == one.path) {
                Some(item) => {
                    one.from_pack = item.from_pack;
                    if !item.from_pack {
                        one.title.clone_from(&item.title);
                    }
                }
                None => one.loose = true,
            }
        }
        prepare(&source, &game_dir)?;
        Ok(mods)
    })
    .await?;
    let options = Options {
        game_dir: place.0.clone(),
        memory_mb: options.memory_mb,
        jvm_args: options.jvm_args.clone(),
        demo: options.demo,
        join: None,
    };
    // Com todos, sem nenhum, as metades, o culpado sozinho e o jogo sem ele.
    let expected = 4 + u64::from(mods.len().max(1).next_power_of_two().ilog2());
    let mut step = 0;
    let mut search = Search::new(&mods);
    let verdict = loop {
        let set = match search.verdict() {
            Ok(verdict) => break verdict,
            Err(Untested(set)) => set,
        };
        step += 1;
        report(Progress {
            done_files: step,
            // Diferente do passo atual, para o último ainda aparecer.
            total_files: expected.max(step + 1),
            ..Progress::default()
        });
        let wanted: Vec<String> = set.iter().map(|one| mods[*one].path.clone()).collect();
        let (from, to) = (content.instances().game_dir(&instance.id)?, place.0.clone());
        blocking(move || {
            let folder = to.join("mods");
            if folder.exists() {
                fs::remove_dir_all(&folder).at(&folder)?;
            }
            fs::create_dir_all(&folder).at(&folder)?;
            for path in wanted {
                link_or_copy(&from.join(&path), &to.join(&path))?;
            }
            Ok(())
        })
        .await?;
        let probe = try_once(installed, paths, session, &options).await?;
        search.learn(set, probe);
    };
    Ok(conclude(&search, verdict, !instance.jvm_args.is_empty()))
}

fn conclude(search: &Search<'_>, verdict: Verdict, custom_args: bool) -> Report {
    let problem = |text: String, fixes| Problem {
        text,
        fixes,
        outside: false,
    };
    let problems = match verdict {
        Verdict::Fine => {
            return Report {
                message: "O jogo abriu normalmente com todos os mods durante o teste. \
                          Inicie a instância novamente."
                    .into(),
                problems: Vec::new(),
            };
        }
        Verdict::NotMods => vec![problem(
            "O jogo não abre nem sem mods. A causa está fora deles.".into(),
            custom_args.then_some(Fix::ResetArgs).into_iter().collect(),
        )],
        Verdict::Found { groups, solved } => {
            let mut problems: Vec<Problem> = groups
                .iter()
                .map(|group| {
                    let titles: Vec<&str> = group
                        .iter()
                        .map(|one| search.mods[*one].title.as_str())
                        .collect();
                    let mut text = match titles.split_last() {
                        Some((last, [])) => format!("O mod {last} impede o jogo de abrir."),
                        Some((last, others)) => format!(
                            "Os mods {} e {last} não funcionam juntos.",
                            others.join(", ")
                        ),
                        None => String::new(),
                    };
                    let first = search.suspect(group);
                    let mut order: Vec<usize> = group.iter().copied().collect();
                    order.sort_by_key(|one| *one != first);
                    let fixes: Vec<Fix> = order
                        .into_iter()
                        .filter_map(|one| fix(search, one))
                        .collect();
                    if fixes.is_empty() {
                        text.push_str(" O modpack instalado precisa de uma versão corrigida.");
                    }
                    problem(text, fixes)
                })
                .collect();
            if !solved {
                problems.push(problem(
                    "Outros mods também impedem o jogo de abrir. Resolva estes e repita a busca."
                        .into(),
                    Vec::new(),
                ));
            }
            problems
        }
    };
    Report {
        message: problems[0].text.clone(),
        problems,
    }
}

/// Desativa o mod e os que dependem dele. Os do modpack são fixos.
fn fix(search: &Search<'_>, one: usize) -> Option<Fix> {
    let target = &search.mods[one];
    if target.from_pack {
        return None;
    }
    if target.loose {
        return Some(Fix::Remove {
            path: target.path.clone(),
            title: target.title.clone(),
        });
    }
    let paths = search
        .dependents(one)
        .into_iter()
        .map(|one| &search.mods[one])
        .filter(|one| !one.from_pack && !one.loose)
        .map(|one| one.path.clone())
        .collect();
    Some(Fix::Disable {
        paths,
        title: target.title.clone(),
    })
}

/// Pasta dos testes, apagada no fim mesmo se a busca for cancelada.
struct Place(PathBuf);

impl Drop for Place {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn prepare(source: &Path, target: &Path) -> Result<()> {
    // Sobra de uma busca interrompida com o launcher.
    if target.exists() {
        fs::remove_dir_all(target).at(target)?;
    }
    fs::create_dir_all(target).at(target)?;
    for entry in fs::read_dir(source).at(source)? {
        let entry = entry.at(source)?;
        let name = entry.file_name();
        if !LEFT_OUT.iter().any(|left| name == *left) {
            copy(&entry.path(), &target.join(&name))?;
        }
    }
    config::edit(target, |text| {
        [("fullscreen", "false"), ("soundCategory_master", "0.0")]
            .into_iter()
            .filter(|(key, _)| {
                text.lines()
                    .any(|line| line.starts_with(&format!("{key}:")))
            })
            .map(|(key, value)| (key.to_owned(), Some(value.to_owned())))
            .collect()
    })
}

/// Copia de verdade: um teste não pode escrever nos arquivos da instância.
fn copy(from: &Path, to: &Path) -> Result<()> {
    let kind = fs::symlink_metadata(from).at(from)?.file_type();
    if kind.is_dir() {
        fs::create_dir_all(to).at(to)?;
        for entry in fs::read_dir(from).at(from)? {
            let entry = entry.at(from)?;
            copy(&entry.path(), &to.join(entry.file_name()))?;
        }
    } else if kind.is_file() {
        fs::copy(from, to).at(to)?;
    }
    // Links podem levar a pastas de fora e não são seguidos.
    Ok(())
}

/// Fecha o jogo se a busca for cancelada.
struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.start_kill();
    }
}

async fn try_once(
    installed: &Installed,
    paths: &Paths,
    session: &Session,
    options: &Options,
) -> Result<Probe> {
    let logs = options.game_dir.join("logs");
    if logs.exists() {
        fs::remove_dir_all(&logs).at(&logs)?;
    }
    let started = SystemTime::now();
    let mut game = Running(launch(installed, paths, session, options).await?);
    let output = Arc::new(Mutex::new(Vec::new()));
    if let Some(stream) = game.0.stdout.take() {
        tokio::spawn(collect(stream, LogParser::new(session), output.clone()));
    }
    if let Some(stream) = game.0.stderr.take() {
        tokio::spawn(collect(stream, LogParser::new(session), output.clone()));
    }
    let mut seen = 0;
    let mut heard = Instant::now();
    let mut ready: Option<Instant> = None;
    loop {
        let ended = tokio::time::timeout(Duration::from_secs(1), game.0.wait())
            .await
            .is_ok();
        let lines = output.lock().unwrap().clone();
        // O loader recusou os mods e pode estar parado na tela dele.
        if let Some(needs) = crash::refused(&lines) {
            return Ok(stop(game, Probe::Needs(needs)).await);
        }
        if ended {
            return Ok(Probe::Failed);
        }
        if lines.len() != seen {
            seen = lines.len();
            heard = Instant::now();
        }
        if ready.is_none() && crash::opened(&lines, &options.game_dir, started) {
            ready = Some(Instant::now());
        }
        if ready.is_some_and(|since| since.elapsed() >= STEADY) {
            return Ok(stop(game, Probe::Opened).await);
        }
        if heard.elapsed() >= SILENCE {
            return Ok(stop(game, Probe::Failed).await);
        }
    }
}

async fn stop(mut game: Running, result: Probe) -> Probe {
    // Nenhum mundo está aberto, então não há o que salvar.
    let _ = game.0.kill().await;
    result
}

async fn collect(
    stream: impl AsyncRead + Unpin,
    mut parser: LogParser,
    output: Arc<Mutex<Vec<String>>>,
) {
    let mut reader = BufReader::new(stream);
    let mut raw = Vec::new();
    while reader
        .read_until(b'\n', &mut raw)
        .await
        .is_ok_and(|n| n > 0)
    {
        let lines = parser.push(String::from_utf8_lossy(&raw).trim_end());
        raw.clear();
        output.lock().unwrap().extend(lines);
    }
}

fn read_mods(folder: &Path) -> Result<Vec<Mod>> {
    if !folder.exists() {
        return Ok(Vec::new());
    }
    let mut mods = Vec::new();
    for entry in fs::read_dir(folder).at(folder)? {
        let entry = entry.at(folder)?;
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        if !name.ends_with(".jar") {
            continue;
        }
        let path = entry.path();
        let file = fs::File::open(&path).at(&path)?;
        let mut one = Mod::default();
        declared(file, &mut one, 0);
        if one.title.is_empty() {
            name.trim_end_matches(".jar").clone_into(&mut one.title);
        }
        one.path = format!("mods/{name}");
        mods.push(one);
    }
    mods.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(mods)
}

/// Lê o que o mod declara, incluindo os embutidos nele. Um arquivo ilegível
/// continua na busca, sem dependências.
fn declared(file: impl Read + Seek, into: &mut Mod, depth: u8) {
    let Ok(mut zip) = zip::ZipArchive::new(file) else {
        return;
    };
    let mut text = |name: &str| {
        let mut text = String::new();
        let entry = zip.by_name(name).ok()?;
        entry.take(1 << 20).read_to_string(&mut text).ok()?;
        Some(text)
    };
    if let Some(json) = text("fabric.mod.json") {
        fabric(&json, into, depth == 0);
    }
    if let Some(json) = text("quilt.mod.json") {
        quilt(&json, into, depth == 0);
    }
    for name in ["META-INF/neoforge.mods.toml", "META-INF/mods.toml"] {
        if let Some(toml) = text(name) {
            forge(&toml, into, depth == 0);
        }
    }
    if let Some(json) = text("mcmod.info") {
        old_forge(&json, into, depth == 0);
    }
    if depth == 3 {
        return;
    }
    let inner: Vec<String> = zip
        .file_names()
        .filter_map(|name| Some(name.ok()?.into_owned()))
        .filter(|name| name.starts_with("META-INF/") && name.ends_with(".jar"))
        .collect();
    for name in inner {
        let mut bytes = Vec::new();
        let read = zip
            .by_name(&name)
            .is_ok_and(|entry| entry.take(64 << 20).read_to_end(&mut bytes).is_ok());
        if read {
            declared(Cursor::new(bytes), into, depth + 1);
        }
    }
}

fn fabric(json: &str, into: &mut Mod, top: bool) {
    let Ok(json) = serde_json::from_str::<serde_json::Value>(json) else {
        return;
    };
    if let Some(name) = json["name"].as_str().filter(|_| top) {
        name.clone_into(&mut into.title);
    }
    into.ids.extend(json["id"].as_str().map(str::to_owned));
    let provides = json["provides"].as_array().into_iter().flatten();
    into.ids
        .extend(provides.filter_map(|id| Some(id.as_str()?.to_owned())));
    let needs = json["depends"].as_object().into_iter().flatten();
    into.needs.extend(needs.map(|(id, _)| id.clone()));
}

fn quilt(json: &str, into: &mut Mod, top: bool) {
    let Ok(json) = serde_json::from_str::<serde_json::Value>(json) else {
        return;
    };
    let json = &json["quilt_loader"];
    if let Some(name) = json["metadata"]["name"].as_str().filter(|_| top) {
        name.clone_into(&mut into.title);
    }
    let id = |value: &serde_json::Value| {
        let id = value.as_str().or(value["id"].as_str())?;
        // "grupo:id"
        Some(id.rsplit(':').next()?.to_owned())
    };
    into.ids.extend(id(&json["id"]));
    let provides = json["provides"].as_array().into_iter().flatten();
    into.ids.extend(provides.filter_map(id));
    let needs = json["depends"].as_array().into_iter().flatten();
    into.needs.extend(
        needs
            .filter(|need| need["optional"].as_bool() != Some(true))
            .filter_map(id),
    );
}

fn forge(toml: &str, into: &mut Mod, top: bool) {
    let mut section = String::new();
    let mut need: Option<String> = None;
    let mut optional = false;
    for line in toml.lines().map(str::trim).chain(["["]) {
        if line.starts_with('[') {
            if let Some(id) = need.take().filter(|_| !optional) {
                into.needs.insert(id);
            }
            optional = false;
            section = line.replace(' ', "");
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = value.trim().trim_start_matches(['"', '\'']);
        let value = value
            .split(['"', '\'', '#'])
            .next()
            .unwrap_or_default()
            .trim();
        match (section.starts_with("[[mods]]"), key.trim()) {
            (true, "modId") => {
                into.ids.insert(value.to_owned());
            }
            (true, "displayName") if top && into.title.is_empty() => {
                value.clone_into(&mut into.title);
            }
            (false, "modId") if section.starts_with("[[dependencies") => {
                need = Some(value.to_owned());
            }
            (false, "mandatory") => optional |= value == "false",
            (false, "type") => optional |= !value.eq_ignore_ascii_case("required"),
            _ => {}
        }
    }
}

/// Até a 1.12.2, a lista é só informativa; o resto se descobre pelo log.
fn old_forge(json: &str, into: &mut Mod, top: bool) {
    let Ok(json) = serde_json::from_str::<serde_json::Value>(json) else {
        return;
    };
    let list = json.get("modList").unwrap_or(&json);
    for one in list.as_array().into_iter().flatten() {
        if let Some(name) = one["name"]
            .as_str()
            .filter(|_| top && into.title.is_empty())
        {
            name.clone_into(&mut into.title);
        }
        into.ids.extend(one["modid"].as_str().map(str::to_owned));
        let needs = one["requiredMods"].as_array().into_iter().flatten();
        into.needs.extend(needs.filter_map(|need| {
            let id = need.as_str()?.split('@').next()?;
            Some(id.to_owned())
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mods(list: &[(&str, &[&str])]) -> Vec<Mod> {
        list.iter()
            .map(|(id, needs)| Mod {
                path: format!("mods/{id}.jar"),
                title: (*id).to_owned(),
                ids: [(*id).to_owned()].into(),
                needs: needs.iter().map(|id| (*id).to_owned()).collect(),
                ..Mod::default()
            })
            .collect()
    }

    /// Busca com respostas simuladas e quantas vezes o jogo abriu.
    fn hunt(mods: &[Mod], probe: impl Fn(&BTreeSet<usize>) -> Probe) -> (Verdict, usize) {
        let mut search = Search::new(mods);
        let mut runs = 0;
        loop {
            match search.verdict() {
                Ok(verdict) => return (verdict, runs),
                Err(Untested(set)) => {
                    let probe = probe(&set);
                    search.learn(set, probe);
                }
            }
            runs += 1;
        }
    }

    /// Um jogo que falha com qualquer um dos grupos.
    fn broken<'a>(bad: &'a [&[usize]]) -> impl Fn(&BTreeSet<usize>) -> Probe + 'a {
        |set| {
            let failed = bad
                .iter()
                .any(|group| group.iter().all(|one| set.contains(one)));
            if failed { Probe::Failed } else { Probe::Opened }
        }
    }

    fn found(groups: &[&[usize]]) -> Verdict {
        Verdict::Found {
            groups: groups
                .iter()
                .map(|group| group.iter().copied().collect())
                .collect(),
            solved: true,
        }
    }

    fn many(count: usize) -> Vec<Mod> {
        let names: Vec<String> = (0..count).map(|n| format!("m{n}")).collect();
        mods(
            &names
                .iter()
                .map(|n| (n.as_str(), &[][..]))
                .collect::<Vec<_>>(),
        )
    }

    #[test]
    fn finds_any_single_mod_in_few_runs() {
        let mods = many(300);
        for bad in [0, 1, 149, 150, 298, 299] {
            let (verdict, runs) = hunt(&mods, broken(&[&[bad]]));
            assert_eq!(verdict, found(&[&[bad]]));
            assert!(runs <= 13, "{runs}");
        }
    }

    #[test]
    fn finds_pairs_and_independent_culprits() {
        let mods = many(20);
        assert_eq!(hunt(&mods, broken(&[&[3, 17]])).0, found(&[&[3, 17]]));
        let (verdict, _) = hunt(&mods, broken(&[&[4], &[9]]));
        let Verdict::Found { groups, solved } = verdict else {
            panic!()
        };
        assert!(solved);
        assert_eq!(
            groups.into_iter().flatten().collect::<BTreeSet<_>>(),
            [4, 9].into()
        );
        assert_eq!(hunt(&mods, broken(&[])).0, Verdict::Fine);
        assert_eq!(hunt(&mods, broken(&[&[]])).0, Verdict::NotMods);
        assert_eq!(hunt(&many(1), broken(&[&[0]])).0, found(&[&[0]]));
        assert_eq!(hunt(&[], broken(&[&[]])).0, Verdict::NotMods);
    }

    #[test]
    fn never_opens_without_what_a_mod_needs() {
        // "z" só declara no log que precisa de "a"; "b" depende de "lib".
        let mods = mods(&[("a", &[]), ("b", &["lib"]), ("lib", &[]), ("z", &[])]);
        let (verdict, _) = hunt(&mods, |set| {
            assert!(!set.contains(&1) || set.contains(&2));
            match (set.contains(&3), set.contains(&0)) {
                (true, false) => Probe::Needs(vec![("z".into(), "a".into())]),
                (true, true) => Probe::Failed,
                _ => Probe::Opened,
            }
        });
        assert_eq!(verdict, found(&[&[3]]));
    }

    #[test]
    fn offers_what_can_be_changed() {
        let mut mods = mods(&[
            ("lib", &[]),
            ("addon", &["lib"]),
            ("pack", &[]),
            ("solto", &[]),
        ]);
        mods[2].from_pack = true;
        mods[3].loose = true;
        let fixes = |bad: &[usize]| {
            let (verdict, _) = hunt(&mods, broken(&[bad]));
            conclude(&Search::new(&mods), verdict, false)
                .problems
                .remove(0)
        };
        let lib = fixes(&[0]);
        assert_eq!(lib.text, "O mod lib impede o jogo de abrir.");
        assert_eq!(
            lib.fixes,
            [Fix::Disable {
                paths: vec!["mods/lib.jar".into(), "mods/addon.jar".into()],
                title: "lib".into()
            }]
        );
        assert!(fixes(&[2]).fixes.is_empty());
        let pair = fixes(&[2, 3]);
        assert_eq!(pair.text, "Os mods pack e solto não funcionam juntos.");
        assert!(matches!(&pair.fixes[..], [Fix::Remove { title, .. }] if title == "solto"));
    }

    #[test]
    fn reads_what_each_loader_declares() {
        let mut one = Mod::default();
        fabric(
            r#"{"id":"a","name":"A","provides":["old-a"],"depends":{"b":"*","minecraft":"1"}}"#,
            &mut one,
            true,
        );
        assert_eq!(one.title, "A");
        assert!(one.ids.contains("old-a") && one.needs.contains("b"));
        let mut one = Mod::default();
        forge(
            "[[mods]]\nmodId=\"create\"\ndisplayName = \"Create\"\n[[dependencies.create]]\n\
             modId=\"flywheel\" # x\nmandatory=true\n[[dependencies.create]]\nmodId='jei'\n\
             type=\"optional\"\n",
            &mut one,
            true,
        );
        assert_eq!(one.title, "Create");
        assert_eq!(one.needs, ["flywheel".to_owned()].into());
        let mut one = Mod::default();
        quilt(
            r#"{"quilt_loader":{"id":"q","metadata":{"name":"Q"},"depends":["qsl",{"id":"g:x"},{"id":"y","optional":true}]}}"#,
            &mut one,
            true,
        );
        assert_eq!(one.needs, ["qsl".to_owned(), "x".to_owned()].into());
    }
}
