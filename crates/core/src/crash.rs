//! Explica por que o jogo não abriu ou fechou, a partir do log.

use std::{
    collections::{BTreeSet, HashSet},
    fs,
    io::{Read, Seek, SeekFrom},
    path::Path,
    time::SystemTime,
};

use serde::{Deserialize, Serialize};

use crate::{
    content::Content,
    instances::Instance,
    modrinth::{ProjectType, Target},
};

/// Do fim do log: o suficiente para um modpack grande.
const MAX_LOG: u64 = 8 << 20;
const DEFAULT_MEMORY_MB: u32 = 2048;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Problem {
    pub text: String,
    pub fixes: Vec<Fix>,
    /// Não tem relação com os mods nem com as opções da instância.
    #[serde(skip)]
    pub outside: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Fix {
    /// Instala o projeto ou troca a versão instalada pela que serve.
    Install {
        project: String,
        title: String,
    },
    Remove {
        path: String,
        title: String,
    },
    Memory {
        mb: u32,
    },
    ResetArgs,
    /// Desativa um mod e os que dependem dele.
    Disable {
        paths: Vec<String>,
        title: String,
    },
    /// Procura o mod que impede o jogo de abrir, testando com menos mods.
    Search,
    /// Desfaz a última atualização de conteúdo.
    Undo,
}

/// Como o jogo terminou.
#[derive(Debug, Clone, Copy, Default)]
pub struct Exit {
    pub success: bool,
    pub signal: Option<i32>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Cause {
    Missing {
        id: String,
        by: String,
    },
    /// `by` não aceita a versão instalada de `id`.
    Version {
        by: String,
        id: String,
        range: String,
    },
    Conflict {
        by: String,
        id: String,
    },
    WrongLoader {
        file: String,
    },
    Broken {
        id: String,
    },
    Memory,
    SystemMemory,
    BadArgument {
        text: String,
    },
    Graphics,
    Native {
        library: String,
    },
    Disk,
}

/// Um mod na pasta da instância.
#[derive(Debug, Clone, Default)]
struct Jar {
    path: String,
    ids: Vec<String>,
    name: String,
    project: Option<String>,
    /// Os de um modpack não podem ser removidos.
    from_pack: bool,
}

/// O que deu errado, com as correções possíveis. Vazio se não souber.
pub async fn diagnose(
    content: &Content,
    instance: &Instance,
    game_dir: &Path,
    output: &[String],
    exit: Exit,
    started: SystemTime,
    total_memory_mb: u32,
) -> Vec<Problem> {
    let mut log = output.join("\n");
    // A saída guardada só tem o fim do log. A saída normal do jogo não é uma
    // falha, a não ser que ele tenha parado na tela de erro do Forge.
    let file = game_dir.join("logs/latest.log");
    // O jogo pode ter caído antes de escrever o dele; o que está lá é antigo.
    if fs::metadata(&file)
        .and_then(|data| data.modified())
        .is_ok_and(|changed| changed >= started)
    {
        log.push('\n');
        log.push_str(&read_end(&file));
    }
    let causes = find(&log, exit);
    if causes.is_empty() {
        return Vec::new();
    }
    let jars = read_jars(content, &instance.id, game_dir);
    let mut problems = Vec::new();
    for cause in causes {
        problems.push(explain(content, instance, &jars, cause, total_memory_mb).await);
    }
    problems
}

/// O jogo passou do carregamento: o som é a última parte antes do menu.
pub fn opened(output: &[String], game_dir: &Path, started: SystemTime) -> bool {
    if menu(output.iter().map(String::as_str)) {
        return true;
    }
    let file = game_dir.join("logs/latest.log");
    fs::metadata(&file)
        .and_then(|data| data.modified())
        .is_ok_and(|changed| changed >= started)
        && menu(read_end(&file).lines())
}

fn menu<'a>(lines: impl Iterator<Item = &'a str>) -> bool {
    let (mut sound, mut old_forge, mut loaded) = (false, false, false);
    for line in lines {
        sound |= [
            "Sound engine started",
            "Error starting SoundSystem",
            "Starting up SoundSystem",
            // Sem placa de som, os anteriores não aparecem.
            "gui.png-atlas",
        ]
        .iter()
        .any(|mark| line.contains(mark));
        old_forge |= line.contains("Forge Mod Loader version ");
        loaded |= line.contains("Forge Mod Loader has successfully loaded");
    }
    // O Forge antigo ainda carrega os mods depois do som.
    sound && (!old_forge || loaded)
}

/// Se o loader recusou os mods, os pares de quem precisa e do que falta.
pub(crate) fn refused(output: &[String]) -> Option<Vec<(String, String)>> {
    let mut found = BTreeSet::new();
    for line in output {
        dependencies(line, &mut found);
    }
    let needs = found.iter().filter_map(|cause| match cause {
        Cause::Missing { id, by } | Cause::Version { by, id, .. } => Some((by.clone(), id.clone())),
        _ => None,
    });
    (!found.is_empty()).then(|| needs.collect())
}

/// Identificadores dos mods na pasta do jogo.
pub fn mod_ids(game_dir: &Path) -> HashSet<String> {
    let Ok(entries) = fs::read_dir(game_dir.join("mods")) else {
        return HashSet::new();
    };
    let mut ids = HashSet::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_lowercase();
        if !name.ends_with(".jar") {
            continue;
        }
        // O OptiFine não se declara como os outros mods.
        if name.contains("optifine") {
            ids.insert("optifine".to_owned());
        }
        ids.extend(jar_ids(&entry.path()).unwrap_or_default().ids);
    }
    ids
}

fn read_end(path: &Path) -> String {
    let read = || -> std::io::Result<Vec<u8>> {
        let mut file = fs::File::open(path)?;
        let size = file.metadata()?.len();
        file.seek(SeekFrom::Start(size.saturating_sub(MAX_LOG)))?;
        let mut bytes = Vec::new();
        file.take(MAX_LOG).read_to_end(&mut bytes)?;
        Ok(bytes)
    };
    String::from_utf8_lossy(&read().unwrap_or_default()).into_owned()
}

/// Causas no log. Vários erros costumam vir de um só, então as que impedem o
/// jogo de abrir escondem as outras.
fn find(log: &str, exit: Exit) -> Vec<Cause> {
    let mut found = BTreeSet::new();
    for line in log.lines() {
        dependencies(line, &mut found);
    }
    if !found.is_empty() {
        // "Falta" vence "versão errada" do mesmo mod: o Quilt e o Fabric
        // repetem o motivo em formatos diferentes.
        let missing: Vec<String> = found
            .iter()
            .filter_map(|cause| match cause {
                Cause::Missing { id, .. } => Some(id.clone()),
                _ => None,
            })
            .collect();
        found.retain(|cause| !matches!(cause, Cause::Version { id, .. } if missing.contains(id)));
        return found.into_iter().collect();
    }
    if exit.success {
        return Vec::new();
    }
    for line in log.lines() {
        if let Some(cause) = failure(line) {
            return vec![cause];
        }
    }
    for line in log.lines() {
        if let Some(id) = blamed(line) {
            return vec![Cause::Broken { id }];
        }
    }
    // SIGKILL sem ninguém pedir: o sistema ficou sem memória.
    if exit.signal == Some(9) {
        return vec![Cause::SystemMemory];
    }
    Vec::new()
}

fn dependencies(line: &str, found: &mut BTreeSet<Cause>) {
    let line = line.trim();
    // Fabric: linhas que não mudam com o idioma do sistema.
    if let Some((_, reasons)) = line
        .split_once("] Reason: [")
        .or(line.split_once(": Reason: ["))
    {
        for (at, _) in reasons.match_indices('{') {
            let Some(by) = reasons[..at].trim_end().rsplit(' ').nth(1) else {
                continue;
            };
            let Some(inside) = reasons[at + 1..].split('}').next() else {
                continue;
            };
            let mut words = inside.splitn(3, ' ');
            let (Some(kind), Some(id)) = (words.next(), words.next()) else {
                continue;
            };
            let range = words.next().unwrap_or_default();
            let range = range
                .strip_prefix("@ [")
                .and_then(|range| range.strip_suffix(']'))
                .unwrap_or(range);
            let (by, id) = (by.to_owned(), id.to_owned());
            match kind {
                // `explain` descobre se o mod falta ou só tem outra versão.
                "depends" => found.insert(Cause::Version {
                    by,
                    id,
                    range: range.to_owned(),
                }),
                "breaks" => found.insert(Cause::Conflict { by, id }),
                _ => false,
            };
        }
        return;
    }
    // Quilt: "A requires any version of b, which is missing!"
    if let Some((by, rest)) = line.split_once(" requires ")
        && let Some(id) = rest
            .strip_suffix(", which is missing!")
            .and_then(|rest| rest.rsplit_once(" of "))
            .map(|(_, id)| last_name(id))
        && !line.starts_with("- ")
    {
        found.insert(Cause::Missing {
            id,
            by: by.to_owned(),
        });
        return;
    }
    // Forge e NeoForge.
    if let (Some(id), Some(by), Some(range), Some(actual)) = (
        between(line, "Mod ID: '", "'"),
        between(line, "Requested by: '", "'"),
        between(line, "Expected range: '", "'"),
        between(line, "Actual version: '", "'"),
    ) {
        let (id, by) = (id.to_owned(), by.to_owned());
        found.insert(if actual == "[MISSING]" {
            Cause::Missing { id, by }
        } else {
            let range = range.to_owned();
            Cause::Version { by, id, range }
        });
        return;
    }
    if let Some(file) = between(line, "File mods/", " is a Fabric mod and cannot be loaded") {
        found.insert(Cause::WrongLoader {
            file: file.to_owned(),
        });
        return;
    }
    // Forge até a 1.12.2: "Mod quark (Quark) requires [autoreglib@[1.3-32,)]"
    if line.contains("MissingModsException: Mod ")
        && let Some((head, list)) = line.split_once(" requires [")
    {
        let by = head
            .rsplit_once("Mod ")
            .map_or(head, |(_, name)| name)
            .split(' ')
            .next()
            .unwrap_or_default();
        // Cada item é `id@[versões]`, ou só `id` se qualquer versão servir.
        for item in list.split(", ") {
            let id = item.split('@').next().unwrap_or_default();
            let id = id.trim_end_matches(']');
            if !id.is_empty() {
                found.insert(Cause::Missing {
                    id: id.to_owned(),
                    by: by.to_owned(),
                });
            }
        }
    }
}

/// `'Nome' (id)` ou só `id`.
fn last_name(text: &str) -> String {
    between(text, "(", ")").unwrap_or(text).trim().to_owned()
}

fn failure(line: &str) -> Option<Cause> {
    let has = |texts: &[&str]| texts.iter().any(|text| line.contains(text));
    if line.contains("java.lang.OutOfMemoryError") && !line.contains("native thread") {
        return Some(Cause::Memory);
    }
    if has(&[
        "insufficient memory for the Java Runtime",
        "Could not reserve enough space",
    ]) {
        return Some(Cause::SystemMemory);
    }
    if let Some(text) = line
        .strip_prefix("Unrecognized VM option ")
        .or(line.strip_prefix("Unrecognized option: "))
        .or(line.strip_prefix("Invalid maximum heap size: "))
    {
        return Some(Cause::BadArgument {
            text: text.trim_matches('\'').to_owned(),
        });
    }
    if has(&["No space left on device"]) {
        return Some(Cause::Disk);
    }
    if has(&[
        "GLFW error 65542",
        "GLFW error 65543",
        "Pixel format not accelerated",
        "No supported graphics backend was found",
        "GLFW error during init",
        "Failed to initialize GLFW",
        "Could not create the Java GL context",
    ]) {
        return Some(Cause::Graphics);
    }
    // "# C  [libGLX_nvidia.so.0+0x123]", do aviso de travamento do Java.
    line.strip_prefix("# C  [")
        .and_then(|rest| rest.split(['+', ']']).next())
        .map(|library| Cause::Native {
            library: library.to_owned(),
        })
}

/// O mod que o próprio jogo aponta como culpado.
fn blamed(line: &str) -> Option<String> {
    if let Some(id) = between(line, "provided by '", "'") {
        return Some(id.to_owned());
    }
    if let Some(id) = between(line, "Mixin apply for mod ", " failed") {
        return Some(id.to_owned());
    }
    if let Some(name) = line.trim().strip_prefix("Failure message: ")
        && let Some((name, _)) = name.split_once(") has failed to load correctly")
    {
        return Some(name.rsplit('(').next()?.to_owned());
    }
    // "Suspected Mods: Nome (id), Version: 1.0"
    let (_, suspects) = line.split_once("Suspected Mod")?;
    let id = between(suspects, "(", ")")?;
    (!["minecraft", "s", "forge", "neoforge"].contains(&id)).then(|| id.to_owned())
}

fn between<'a>(text: &'a str, start: &str, end: &str) -> Option<&'a str> {
    let from = text.find(start)? + start.len();
    let length = text[from..].find(end)?;
    Some(&text[from..from + length])
}

fn read_jars(content: &Content, id: &str, game_dir: &Path) -> Vec<Jar> {
    let items = content
        .state(id)
        .map(|state| state.items)
        .unwrap_or_default();
    let Ok(entries) = fs::read_dir(game_dir.join("mods")) else {
        return Vec::new();
    };
    entries
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter(|name| name.ends_with(".jar"))
        .map(|file| {
            let path = format!("mods/{file}");
            let mut jar = jar_ids(&game_dir.join(&path)).unwrap_or_default();
            if let Some(item) = items.iter().find(|item| item.path == path) {
                jar.project.clone_from(&item.project);
                jar.from_pack = item.from_pack;
                if !item.from_pack {
                    jar.name.clone_from(&item.title);
                }
            }
            if jar.name.is_empty() {
                file.trim_end_matches(".jar").clone_into(&mut jar.name);
            }
            jar.path = path;
            jar
        })
        .collect()
}

/// Identificadores e nome que o mod declara.
fn jar_ids(path: &Path) -> Option<Jar> {
    let mut zip = zip::ZipArchive::new(fs::File::open(path).ok()?).ok()?;
    let mut read = |name: &str| {
        let mut text = String::new();
        let entry = zip.by_name(name).ok()?;
        entry.take(1 << 20).read_to_string(&mut text).ok()?;
        Some(text)
    };
    for name in ["fabric.mod.json", "quilt.mod.json", "mcmod.info"] {
        let Some(json) =
            read(name).and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        else {
            continue;
        };
        let json = json.get("quilt_loader").unwrap_or(&json);
        let json = json.get("modList").or(json.get(0)).unwrap_or(json);
        let json = json.get(0).unwrap_or(json);
        let field = |name: &str| Some(json.get(name)?.as_str()?.to_owned());
        return Some(Jar {
            ids: vec![field("id").or_else(|| field("modid"))?],
            name: field("name").unwrap_or_default(),
            ..Jar::default()
        });
    }
    let toml = read("META-INF/neoforge.mods.toml").or_else(|| read("META-INF/mods.toml"))?;
    let mut jar = Jar::default();
    let mut in_mods = false;
    for line in toml.lines().map(str::trim) {
        if line.starts_with('[') {
            in_mods = line.replace(' ', "").starts_with("[[mods]]");
        }
        let Some((key, value)) = line.split_once('=').filter(|_| in_mods) else {
            continue;
        };
        let value = value.trim().trim_start_matches(['"', '\'']);
        let value = value.split(['"', '\'']).next().unwrap_or_default();
        match key.trim() {
            "modId" => jar.ids.push(value.to_owned()),
            "displayName" if jar.name.is_empty() => value.clone_into(&mut jar.name),
            _ => {}
        }
    }
    Some(jar)
}

async fn explain(
    content: &Content,
    instance: &Instance,
    jars: &[Jar],
    cause: Cause,
    total_memory_mb: u32,
) -> Problem {
    let jar = |id: &str| {
        jars.iter()
            .find(|jar| jar.ids.iter().any(|known| known == id) || jar.name == id)
    };
    let name = |id: &str| jar(id).map_or(id, |jar| jar.name.as_str()).to_owned();
    let remove = |id: &str| {
        let jar = jar(id).filter(|jar| !jar.from_pack)?;
        Some(Fix::Remove {
            path: jar.path.clone(),
            title: jar.name.clone(),
        })
    };
    let swap = |id: &str| {
        let jar = jar(id)?;
        Some(Fix::Install {
            project: jar.project.clone()?,
            title: jar.name.clone(),
        })
    };
    let outside = matches!(
        cause,
        Cause::Memory
            | Cause::SystemMemory
            | Cause::BadArgument { .. }
            | Cause::Graphics
            | Cause::Disk
    );
    let problem = |text: String, fixes: Vec<Option<Fix>>| Problem {
        text,
        outside,
        fixes: fixes.into_iter().flatten().collect(),
    };
    match cause {
        Cause::Version { by, id, range } => {
            let by_name = name(&by);
            let of = platform(&id);
            if of.is_none() && jar(&id).is_none() {
                return Box::pin(explain(
                    content,
                    instance,
                    jars,
                    Cause::Missing { id, by },
                    total_memory_mb,
                ))
                .await;
            }
            let text = match of {
                Some("Minecraft") => format!(
                    "{by_name} requer outra versão do Minecraft ({range}). Versão desta instância: {}.",
                    instance.version
                ),
                Some(of) => format!("{by_name} requer outra versão de {of} ({range})."),
                None => format!("{by_name} requer outra versão de {} ({range}).", name(&id)),
            };
            let other = if of.is_none() { swap(&id) } else { None };
            problem(text, vec![other.or_else(|| swap(&by)), remove(&by)])
        }
        Cause::Missing { id, by } => {
            let by_name = name(&by);
            let found = search(content, instance, &id).await;
            let wanted = match &found {
                Some(Fix::Install { title, .. }) => title.clone(),
                _ => id,
            };
            problem(
                format!("{by_name} requer o mod {wanted}, que não está instalado."),
                vec![found, remove(&by)],
            )
        }
        Cause::Conflict { by, id } => problem(
            format!("{} é incompatível com {}.", name(&by), name(&id)),
            vec![remove(&by), remove(&id)],
        ),
        Cause::WrongLoader { file } => {
            let path = format!("mods/{file}");
            let found = jars.iter().find(|jar| jar.path == path);
            let title = found.map_or(file, |jar| jar.name.clone());
            let fixed = found.is_some_and(|jar| jar.from_pack);
            problem(
                format!("{title} é um mod para Fabric, incompatível com o loader desta instância."),
                vec![(!fixed).then_some(Fix::Remove { path, title })],
            )
        }
        Cause::Broken { id } => problem(
            format!("O mod {} causou o encerramento do jogo.", name(&id)),
            vec![swap(&id), remove(&id)],
        ),
        Cause::Memory => {
            let used = instance.memory_mb.unwrap_or(DEFAULT_MEMORY_MB);
            let mb = (used + used / 2).max(4096).next_multiple_of(512);
            // Mais da metade do computador deixaria o resto do sistema sem RAM.
            let fits = mb <= total_memory_mb / 2;
            problem(
                if fits {
                    "Memória insuficiente para o jogo.".to_owned()
                } else {
                    "Memória insuficiente para o jogo. Reduza a quantidade de mods ou a distância de \
                     renderização."
                        .to_owned()
                },
                vec![fits.then_some(Fix::Memory { mb })],
            )
        }
        Cause::SystemMemory => problem(
            "Memória insuficiente no sistema. Feche outros programas ou reduza a RAM máxima da \
             instância."
                .to_owned(),
            vec![],
        ),
        Cause::BadArgument { text } => problem(
            format!("Argumento do Java inválido: “{text}”."),
            vec![(!instance.jvm_args.is_empty()).then_some(Fix::ResetArgs)],
        ),
        Cause::Graphics => problem(
            "Falha ao inicializar a placa de vídeo. Atualize os drivers e reinicie o sistema."
                .to_owned(),
            vec![],
        ),
        Cause::Native { library } => problem(
            format!(
                "Falha em {library}. As causas mais comuns são o driver de vídeo ou um mod gráfico."
            ),
            vec![],
        ),
        Cause::Disk => problem("Espaço em disco insuficiente.".to_owned(), vec![]),
    }
}

/// Nome do que não é um mod.
fn platform(id: &str) -> Option<&'static str> {
    Some(match id.to_lowercase().as_str() {
        "minecraft" => "Minecraft",
        "java" => "Java",
        "fabricloader" => "Fabric",
        "quilt_loader" => "Quilt",
        "forge" => "Forge",
        "neoforge" => "NeoForge",
        _ => return None,
    })
}

/// Procura no Modrinth o projeto de um identificador, só entre os que servem
/// nesta instância. Um nome só parecido não basta.
async fn search(content: &Content, instance: &Instance, id: &str) -> Option<Fix> {
    let slug = match id {
        "fabric" => "fabric-api",
        "cloth-config2" | "cloth_config" => "cloth-config",
        "yet_another_config_lib_v3" | "yet_another_config_lib" => "yacl",
        "kotlinforforge" => "kotlin-for-forge",
        "forgeconfigapiport" => "forge-config-api-port",
        other => other,
    };
    let plain = |text: &str| -> String {
        let text = text.to_lowercase();
        text.chars().filter(|c| c.is_alphanumeric()).collect()
    };
    let wanted = plain(slug);
    let target = Target {
        minecraft: instance.version.clone(),
        loader: instance.loader.clone(),
    };
    let query = slug.replace(['_', '-'], " ");
    let page = content
        .api()
        .search(&query, ProjectType::Mod, Some(&target), None, 0)
        .await
        .ok()?;
    let hit = page.hits.into_iter().find(|hit| {
        let slug = plain(&hit.slug);
        slug == wanted || slug.strip_suffix("api") == Some(&wanted)
    })?;
    Some(Fix::Install {
        project: hit.project_id,
        title: hit.title,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const FAILED: Exit = Exit {
        success: false,
        signal: None,
    };
    const CLOSED: Exit = Exit {
        success: true,
        signal: None,
    };

    fn missing(id: &str, by: &str) -> Cause {
        Cause::Missing {
            id: id.into(),
            by: by.into(),
        }
    }

    fn version(by: &str, id: &str, range: &str) -> Cause {
        Cause::Version {
            by: by.into(),
            id: id.into(),
            range: range.into(),
        }
    }

    // As linhas abaixo saíram de jogos reais, quebrados de propósito.

    #[test]
    fn reads_dependency_errors_of_each_loader() {
        let fabric = "[main/INFO] Reason: [HARD_DEP exemplo 1.0.0 {depends fabric-api @ [*]}, HARD_DEP exemplo 1.0.0 {depends cloth-config2 @ [>=15.0.0]}]\n\
            [main/INFO] Fix: add [add:fabric-api 1 ([(-∞,∞)])], remove [], replace []\n\
            \t - Mod 'Mod de Exemplo' (exemplo) 1.0.0 requires any version of fabric-api, which is missing!";
        assert_eq!(
            find(fabric, FAILED),
            [
                version("exemplo", "cloth-config2", ">=15.0.0"),
                version("exemplo", "fabric-api", "*")
            ]
        );
        let old = "[INFO] [FabricLoader/Resolution]: Reason: [HARD_DEP sodium 0.5.13+mc1.20.1 {depends minecraft @ [1.20.1]}]";
        assert_eq!(
            find(old, FAILED),
            [version("sodium", "minecraft", "1.20.1")]
        );
        let quilt = "-- Error 1 --\n\nMod de Exemplo requires any version of fabric-api, which is missing!\n\
            Mod de Exemplo requires version [15.0.0, ∞) of cloth-config2, which is missing!";
        assert_eq!(
            find(quilt, FAILED),
            [
                missing("cloth-config2", "Mod de Exemplo"),
                missing("fabric-api", "Mod de Exemplo")
            ]
        );
        let forge = "[Client thread/FATAL] net.minecraftforge.fml.common.MissingModsException: Mod quark (Quark) requires [autoreglib@[1.3-32,)]";
        assert_eq!(find(forge, FAILED), [missing("autoreglib", "quark")]);
        let any = "[Client thread/FATAL]: net.minecraftforge.fml.common.MissingModsException: Mod silencio (Silencio) requires [jei, baubles@[1.5,1.6), ctm]";
        let mut found = find(any, FAILED);
        found.sort();
        assert_eq!(
            found,
            ["baubles", "ctm", "jei"].map(|id| missing(id, "silencio"))
        );
    }

    #[test]
    fn explains_the_neoforge_error_screen_even_after_a_normal_exit() {
        let log = "[main/WARN] Skipping jar. File mods/sodium.jar is a Fabric mod and cannot be loaded\n\
            [main/ERROR] Missing or unsupported mandatory dependencies:\n\
            \tMod ID: 'mezz_config', Requested by: 'jei', Expected range: '[0.6.10,1.0.0)', Actual version: '[MISSING]'\n\
            \tMod ID: 'minecraft', Requested by: 'jei', Expected range: '[1.21.4,1.21.5)', Actual version: '1.21.1'";
        assert_eq!(
            find(log, CLOSED),
            [
                missing("mezz_config", "jei"),
                version("jei", "minecraft", "[1.21.4,1.21.5)"),
                Cause::WrongLoader {
                    file: "sodium.jar".into()
                },
            ]
        );
    }

    #[test]
    fn finds_other_failures_only_when_the_game_failed() {
        let memory = "[ERROR] [FabricLoader/]: Uncaught exception in thread \"main\"\njava.lang.OutOfMemoryError: Java heap space";
        assert_eq!(find(memory, FAILED), [Cause::Memory]);
        assert_eq!(find(memory, CLOSED), []);
        let broken = "java.lang.RuntimeException: Could not execute entrypoint stage 'main' due to errors, provided by 'quebrado' at 'nao.existe.Classe'!";
        assert_eq!(
            find(broken, FAILED),
            [Cause::Broken {
                id: "quebrado".into()
            }]
        );
        assert_eq!(
            find("Unrecognized VM option 'UseTudo'", FAILED),
            [Cause::BadArgument {
                text: "UseTudo".into()
            }]
        );
        assert_eq!(
            find("# C  [libGLX_nvidia.so.0+0x1f]", FAILED),
            [Cause::Native {
                library: "libGLX_nvidia.so.0".into()
            }]
        );
        let killed = Exit {
            success: false,
            signal: Some(9),
        };
        assert_eq!(find("", killed), [Cause::SystemMemory]);
        assert_eq!(find("nada de útil", FAILED), []);
    }

    #[test]
    fn reads_the_identifiers_of_each_kind_of_mod() {
        use std::io::Write;
        let dir = tempfile::tempdir().unwrap();
        let read = |name: &str, text: &str| {
            let path = dir.path().join("a.jar");
            let mut zip = zip::ZipWriter::new(fs::File::create(&path).unwrap());
            zip.start_file(name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(text.as_bytes()).unwrap();
            zip.finish().unwrap();
            let jar = jar_ids(&path).unwrap();
            (jar.ids.join(","), jar.name)
        };
        let expected = ("a".to_owned(), "Mod A".to_owned());
        assert_eq!(
            read("fabric.mod.json", r#"{"id":"a","name":"Mod A"}"#),
            expected
        );
        assert_eq!(
            read("mcmod.info", r#"[{"modid":"a","name":"Mod A"}]"#),
            expected
        );
        assert_eq!(
            read(
                "mcmod.info",
                r#"{"modList":[{"modid":"a","name":"Mod A"}]}"#
            ),
            expected
        );
        let toml =
            "[[mods]]\nmodId = \"a\" # id\ndisplayName='Mod A'\n[[dependencies.a]]\nmodId=\"b\"";
        assert_eq!(read("META-INF/mods.toml", toml), expected);
    }
}
