//! Espaço em disco: quanto cada instância ocupa e quais arquivos
//! compartilhados nenhuma usa mais.
//!
//! Só sai o que o launcher sabe baixar de novo. Na dúvida, o arquivo fica.

use std::{
    collections::{HashMap, HashSet},
    fs,
    io::ErrorKind,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use serde::Serialize;

use crate::{
    error::{IoContext, Result},
    instances::Instances,
    loaders::{self, Loader, Overlay, library_path},
    paths::{Paths, safe_join},
    version::{AssetIndex, Library, Version},
};

/// O que chegou há pouco pode ser de uma instância ainda em criação.
const RECENT: Duration = Duration::from_secs(60 * 60);

/// Bytes de cada parte de uma instância.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Parts {
    pub worlds: u64,
    pub mods: u64,
    /// Pacotes de recursos e shaders.
    pub packs: u64,
    pub screenshots: u64,
    pub other: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Usage {
    pub instances: HashMap<String, Parts>,
    /// Arquivos do jogo, dos loaders e do Java em uso.
    pub game: u64,
    pub unused: Unused,
}

/// Bytes que a limpeza libera.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Unused {
    pub versions: u64,
    pub java: u64,
    pub mods: u64,
}

/// Caminhos a apagar.
#[derive(Default)]
struct Plan {
    versions: Vec<PathBuf>,
    java: Vec<PathBuf>,
    mods: Vec<PathBuf>,
}

pub fn measure(paths: &Paths, instances: &Instances, config_dir: &Path) -> Result<Usage> {
    let mut parts = HashMap::new();
    for instance in instances.list()? {
        parts.insert(
            instance.id.clone(),
            measure_instance(&instances.dir(&instance.id)?),
        );
    }
    let plan = plan(paths, instances, config_dir)?;
    let unused = Unused {
        versions: freed(&plan.versions),
        java: freed(&plan.java),
        mods: freed(&plan.mods),
    };
    let shared = [
        paths.root.join("versions"),
        paths.libraries(),
        paths.assets(),
        paths.runtimes(),
    ];
    let shared: Vec<_> = shared.into_iter().filter(|dir| owned(dir)).collect();
    Ok(Usage {
        instances: parts,
        game: disk(&shared).saturating_sub(unused.versions + unused.java),
        unused,
    })
}

/// Apaga o que nenhuma instância usa. Nenhum jogo pode estar aberto ou sendo
/// instalado.
pub fn clean(paths: &Paths, instances: &Instances, config_dir: &Path) -> Result<()> {
    let plan = plan(paths, instances, config_dir)?;
    for path in [plan.versions, plan.java, plan.mods].into_iter().flatten() {
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.is_dir() {
            fs::remove_dir_all(&path).at(&path)?;
        } else {
            fs::remove_file(&path).at(&path)?;
        }
    }
    Ok(())
}

fn measure_instance(dir: &Path) -> Parts {
    let game = dir.join("minecraft");
    let size = |path: PathBuf| files(&path).map(|(_, meta)| meta.len()).sum::<u64>();
    let mut parts = Parts {
        worlds: size(game.join("saves")) + size(game.join("backups")),
        mods: size(game.join("mods")),
        packs: size(game.join("resourcepacks")) + size(game.join("shaderpacks")),
        screenshots: size(game.join("screenshots")),
        other: 0,
    };
    let known = parts.worlds + parts.mods + parts.packs + parts.screenshots;
    parts.other = size(dir.to_owned()).saturating_sub(known);
    parts
}

/// Arquivos dentro de `path`, ou ele mesmo. Links não são seguidos.
fn files(path: &Path) -> impl Iterator<Item = (PathBuf, fs::Metadata)> {
    let mut left = vec![path.to_owned()];
    std::iter::from_fn(move || {
        while let Some(path) = left.pop() {
            let Ok(meta) = fs::symlink_metadata(&path) else {
                continue;
            };
            if meta.is_dir() {
                left.extend(entries(&path));
            } else {
                return Some((path, meta));
            }
        }
        None
    })
}

fn entries(dir: &Path) -> Vec<PathBuf> {
    fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(|entry| Some(entry.ok()?.path()))
        .collect()
}

/// Ocupado por arquivos com vários nomes conta uma vez.
fn disk(paths: &[PathBuf]) -> u64 {
    let mut seen = HashSet::new();
    let all = paths.iter().flat_map(|path| files(path));
    all.filter(|(_, meta)| seen.insert((meta.dev(), meta.ino())))
        .map(|(_, meta)| meta.len())
        .sum()
}

/// Apagar um nome só libera espaço se for o último do arquivo.
fn freed(paths: &[PathBuf]) -> u64 {
    let mut names: HashMap<(u64, u64), (u64, u64, u64)> = HashMap::new();
    for (_, meta) in paths.iter().flat_map(|path| files(path)) {
        let one = names
            .entry((meta.dev(), meta.ino()))
            .or_insert((0, meta.nlink(), meta.len()));
        one.0 += 1;
    }
    names
        .values()
        .filter(|(found, links, _)| found >= links)
        .map(|(_, _, size)| size)
        .sum()
}

/// Uma pasta que é um link pode ser de outro launcher.
fn owned(dir: &Path) -> bool {
    fs::symlink_metadata(dir).is_ok_and(|meta| meta.is_dir())
}

fn read<T: serde::de::DeserializeOwned>(path: &Path) -> Option<T> {
    serde_json::from_slice(&fs::read(path).ok()?).ok()
}

/// Um Minecraft, com ou sem loader, que alguma instância usa ou pode voltar a
/// usar ao desfazer uma mudança.
type Used = (String, Option<Loader>);

fn plan(paths: &Paths, instances: &Instances, config_dir: &Path) -> Result<Plan> {
    let mut plan = Plan::default();
    // Uma pasta ilegível, como a de um disco desmontado, pode esconder
    // instâncias: sem saber o que elas usam, nada sai.
    let Some((used, hashes)) = in_use(instances.root(), config_dir) else {
        return Ok(plan);
    };
    plan_versions(paths, &used, &mut plan)?;
    plan_mods(&paths.root.join("store"), &hashes, &mut plan);
    Ok(plan)
}

/// O que as instâncias usam, ou `None` se alguma não puder ser lida.
fn in_use(root: &Path, config_dir: &Path) -> Option<(Vec<Used>, HashSet<String>)> {
    let mut used = Vec::new();
    let mut hashes = HashSet::new();
    // Todas as pastas, mesmo as que não aparecem na lista por um arquivo
    // danificado.
    for entry in fs::read_dir(root).ok()? {
        let dir = entry.ok()?.path();
        if dir.is_file() {
            continue;
        }
        used.push(used_by(&read(&dir.join("instance.json"))?)?);
        for entry in existing(&dir.join("history"))? {
            used.push(used_by(&read(&entry.join("snapshot.json"))?)?);
            mentioned(&entry, &mut hashes)?;
        }
        mentioned(&dir, &mut hashes)?;
    }
    mentioned(config_dir, &mut hashes)?;
    Some((used, hashes))
}

/// O que há na pasta, que pode não existir. `None` se ela não puder ser lida.
fn existing(dir: &Path) -> Option<Vec<PathBuf>> {
    match fs::read_dir(dir) {
        Ok(all) => all.map(|entry| Some(entry.ok()?.path())).collect(),
        Err(e) if e.kind() == ErrorKind::NotFound => Some(Vec::new()),
        Err(_) => None,
    }
}

fn used_by(value: &serde_json::Value) -> Option<Used> {
    let version = value["version"].as_str()?.to_owned();
    let loader = serde_json::from_value(value["loader"].clone()).ok()?;
    Some((version, loader))
}

/// Hashes citados nos arquivos `.json` da pasta, sem entrar nas de dentro.
fn mentioned(dir: &Path, into: &mut HashSet<String>) -> Option<()> {
    for path in existing(dir)? {
        if path.extension().is_some_and(|kind| kind == "json") {
            let text = fs::read_to_string(&path).ok()?;
            let words = text.split(|c: char| !c.is_ascii_hexdigit());
            into.extend(words.filter(|word| word.len() == 40).map(str::to_lowercase));
        }
    }
    Some(())
}

/// O que o launcher sabe sobre uma pasta de `versions`.
#[derive(Default)]
struct Described {
    libraries: Vec<Library>,
    /// Só a versão do próprio jogo diz os outros.
    java: Option<String>,
    assets: Option<String>,
}

fn describe(dir: &Path) -> Option<Described> {
    if let Some(overlay) = read::<Overlay>(&dir.join("loader.json")) {
        return Some(Described {
            libraries: overlay.libraries().to_vec(),
            ..Described::default()
        });
    }
    let name = dir.file_name()?.to_str()?;
    let version: Version = read(&dir.join(format!("{name}.json")))?;
    Some(Described {
        java: Some(
            version
                .java_version
                .as_ref()
                .map_or("jre-legacy", |java| java.component.as_str())
                .to_owned(),
        ),
        assets: version.asset_index.map(|index| index.id),
        libraries: version.libraries,
    })
}

fn library_files(described: &Described, folder: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for library in &described.libraries {
        files.extend(library_path(library, folder).ok().flatten());
        if let Some(native) = library.native() {
            files.extend(safe_join(folder, &native.path).ok());
        }
    }
    files
}

fn plan_versions(paths: &Paths, used: &[Used], plan: &mut Plan) -> Result<()> {
    let root = paths.root.join("versions");
    let mut wanted = HashSet::new();
    for (version, loader) in used {
        wanted.insert(paths.version_dir(version)?);
        if let Some(loader) = loader {
            wanted.insert(paths.version_dir(&loaders::version_id(loader, version))?);
        }
    }
    let mut kept = Vec::new();
    let mut gone = Vec::new();
    for dir in entries(&root).into_iter().filter(|path| owned(path)) {
        if wanted.contains(&dir) {
            // Instalação pela metade ou ilegível: não dá para saber do que
            // ela precisa.
            let Some(described) = describe(&dir) else {
                return Ok(());
            };
            kept.push(described);
        } else {
            gone.push(dir);
        }
    }
    let libraries = paths.libraries();
    let needed: HashSet<PathBuf> = kept
        .iter()
        .flat_map(|one| library_files(one, &libraries))
        .collect();
    if owned(&libraries) {
        // Instaladores geram arquivos que nenhuma lista cita; só saem os
        // citados pelas versões que também saem.
        let mut seen = HashSet::new();
        for file in gone
            .iter()
            .filter_map(|dir| describe(dir))
            .flat_map(|one| library_files(&one, &libraries))
        {
            if !needed.contains(&file) && file.is_file() && seen.insert(file.clone()) {
                plan.versions.push(file);
            }
        }
    }
    if owned(&root) {
        plan.versions.append(&mut gone);
    }
    let assets = paths.assets();
    if owned(&assets) {
        let indexes: HashSet<&str> = kept
            .iter()
            .filter_map(|one| one.assets.as_deref())
            .collect();
        plan_assets(&assets, &indexes, plan);
    }
    if owned(&paths.runtimes()) {
        let java: HashSet<&str> = kept.iter().filter_map(|one| one.java.as_deref()).collect();
        plan.java = entries(&paths.runtimes())
            .into_iter()
            .filter(|dir| owned(dir) && !named(dir, &java))
            .collect();
    }
    Ok(())
}

fn named(path: &Path, names: &HashSet<&str>) -> bool {
    path.file_stem()
        .filter(|_| path.is_file())
        .or(path.file_name())
        .and_then(|name| name.to_str())
        .is_none_or(|name| names.contains(name))
}

fn plan_assets(assets: &Path, indexes: &HashSet<&str>, plan: &mut Plan) {
    let mut needed = HashSet::new();
    for id in indexes {
        let Some(index) = read::<AssetIndex>(&assets.join(format!("indexes/{id}.json"))) else {
            return;
        };
        needed.extend(index.objects.into_values().map(|object| object.hash));
    }
    for folder in ["indexes", "virtual"] {
        let all = entries(&assets.join(folder)).into_iter();
        plan.versions
            .extend(all.filter(|path| !named(path, indexes)));
    }
    plan.versions.extend(
        hashed(&assets.join("objects"))
            .filter(|(name, _)| !needed.contains(name))
            .map(|(_, path)| path),
    );
}

fn plan_mods(store: &Path, needed: &HashSet<String>, plan: &mut Plan) {
    if !owned(store) {
        return;
    }
    let old = |path: &Path| {
        fs::metadata(path)
            .and_then(|meta| meta.modified())
            .is_ok_and(|time| {
                SystemTime::now()
                    .duration_since(time)
                    .is_ok_and(|age| age > RECENT)
            })
    };
    plan.mods = hashed(store)
        .filter(|(name, path)| !needed.contains(name) && old(path))
        .map(|(_, path)| path)
        .collect();
}

/// Arquivos guardados como `ab/abcdef…`, com o hash no nome.
fn hashed(folder: &Path) -> impl Iterator<Item = (String, PathBuf)> {
    entries(folder)
        .into_iter()
        .filter(|dir| owned(dir))
        .flat_map(|dir| entries(&dir))
        .filter_map(|path| {
            let name = path.file_name()?.to_str()?.to_owned();
            let ok = name.len() == 40 && name.bytes().all(|b| b.is_ascii_hexdigit());
            ok.then_some((name, path))
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{config::GameConfig, files::write, loaders::Kind};
    use serde_json::json;

    struct Setup {
        _dir: tempfile::TempDir,
        paths: Paths,
        instances: Instances,
        config: PathBuf,
    }

    fn hash(letter: char) -> String {
        letter.to_string().repeat(40)
    }

    impl Setup {
        fn put(&self, path: &str, text: &str) {
            write(&self.paths.root.join(path), text.as_bytes()).unwrap();
        }

        fn has(&self, path: &str) -> bool {
            self.paths.root.join(path).exists()
        }

        fn version(&self, id: &str, assets: &str, java: &str, libraries: &[&str]) {
            let file = json!({"url": "", "sha1": "", "size": 1});
            let libraries: Vec<_> = libraries.iter().map(|name| json!({"name": name})).collect();
            let version = json!({
                "id": id, "mainClass": "A", "type": "release",
                "assetIndex": {"id": assets, "url": "", "sha1": "", "size": 1},
                "downloads": {"client": file},
                "javaVersion": {"component": java, "majorVersion": 8},
                "libraries": libraries,
            });
            self.put(&format!("versions/{id}/{id}.json"), &version.to_string());
            self.put(&format!("versions/{id}/{id}.jar"), "0123456789");
        }

        fn index(&self, id: &str, objects: &[char]) {
            let all: HashMap<String, _> = objects
                .iter()
                .map(|one| (one.to_string(), json!({"hash": hash(*one), "size": 1})))
                .collect();
            self.put(
                &format!("assets/indexes/{id}.json"),
                &json!({"objects": all}).to_string(),
            );
            for one in objects {
                self.put(&format!("assets/objects/{one}{one}/{}", hash(*one)), "x");
            }
        }

        fn mod_file(&self, letter: char) -> String {
            let path = format!("store/{letter}{letter}/{}", hash(letter));
            self.put(&path, "mod");
            let file = fs::File::open(self.paths.root.join(&path)).unwrap();
            file.set_modified(SystemTime::now() - RECENT * 2).unwrap();
            path
        }

        fn clean(&self) {
            clean(&self.paths, &self.instances, &self.config).unwrap();
        }
    }

    fn setup() -> Setup {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::new(dir.path().join("dados"));
        let instances = Instances::new(paths.root.join("instances"));
        let loader = Loader {
            kind: Kind::Fabric,
            version: "1".into(),
        };
        instances
            .create("Nova", "2.0", Some(loader), &GameConfig::default())
            .unwrap();
        let s = Setup {
            config: dir.path().join("config"),
            _dir: dir,
            paths,
            instances,
        };
        s.version("1.0", "velho", "java-velho", &["a:comum:1", "a:velha:1"]);
        s.version("2.0", "novo", "java-novo", &["a:comum:1"]);
        s.put(
            "versions/fabric-1-2.0/loader.json",
            &json!({"mainClass": "B", "libraries": [{"name": "a:loader:1"}]}).to_string(),
        );
        s.index("velho", &['a', 'b']);
        s.index("novo", &['b', 'c']);
        for name in ["comum", "velha", "loader", "gerada"] {
            s.put(&format!("libraries/a/{name}/1/{name}-1.jar"), "lib");
        }
        s.put("runtimes/java-velho/bin/java", "java");
        s.put("runtimes/java-novo/bin/java", "java");
        s.put("versions/manifest.json", "{}");
        s
    }

    #[test]
    fn removes_only_what_no_instance_uses() {
        let s = setup();
        let used = s.mod_file('1');
        let undone = s.mod_file('2');
        let shared = s.mod_file('3');
        let unused = s.mod_file('4');
        s.put("store/55/5555555555555555555555555555555555555555", "novo");
        s.put(
            "instances/nova/content.json",
            &json!({"items": [{"sha1": hash('1')}]}).to_string(),
        );
        s.put(
            "instances/nova/history/1/snapshot.json",
            &json!({"version": "2.0", "loader": null, "state": hash('2')}).to_string(),
        );
        write(
            &s.config.join("packs.json"),
            json!([hash('3')]).to_string().as_bytes(),
        )
        .unwrap();
        s.put("instances/nova/minecraft/saves/m/level.dat", "mundo");

        let usage = measure(&s.paths, &s.instances, &s.config).unwrap();
        assert_eq!(usage.instances["nova"].worlds, 5);
        assert_eq!(usage.unused.java, 4);
        assert_eq!(usage.unused.mods, 3);
        assert!(usage.unused.versions > 10 && usage.game > 10);

        s.clean();
        for gone in [
            "versions/1.0",
            "libraries/a/velha/1/velha-1.jar",
            "assets/indexes/velho.json",
            &format!("assets/objects/aa/{}", hash('a')),
            "runtimes/java-velho",
            &unused,
        ] {
            assert!(!s.has(gone), "{gone}");
        }
        for kept in [
            "versions/2.0/2.0.jar",
            "versions/fabric-1-2.0/loader.json",
            "versions/manifest.json",
            "libraries/a/comum/1/comum-1.jar",
            "libraries/a/loader/1/loader-1.jar",
            "libraries/a/gerada/1/gerada-1.jar",
            &format!("assets/objects/bb/{}", hash('b')),
            &format!("assets/objects/cc/{}", hash('c')),
            "runtimes/java-novo/bin/java",
            "store/55/5555555555555555555555555555555555555555",
            "instances/nova/minecraft/saves/m/level.dat",
            &used,
            &undone,
            &shared,
        ] {
            assert!(s.has(kept), "{kept}");
        }
        let after = measure(&s.paths, &s.instances, &s.config).unwrap();
        assert_eq!(after.unused, Unused::default());
    }

    #[test]
    fn a_version_that_can_come_back_stays() {
        let s = setup();
        s.put(
            "instances/nova/history/1/snapshot.json",
            &json!({"version": "1.0", "loader": null}).to_string(),
        );
        s.clean();
        assert!(s.has("versions/1.0/1.0.jar") && s.has("runtimes/java-velho"));
    }

    #[test]
    fn leaves_everything_when_in_doubt() {
        // Uma instância ilegível.
        let s = setup();
        let stored = s.mod_file('4');
        s.put("instances/outra/instance.json", "{");
        s.clean();
        assert!(s.has("versions/1.0") && s.has(&stored));

        // Um registro de desfazer danificado.
        let s = setup();
        s.put("instances/nova/history/1/snapshot.json", "{");
        s.clean();
        assert!(s.has("versions/1.0"));

        // A pasta de instâncias em um disco desmontado.
        let s = setup();
        let stored = s.mod_file('4');
        let root = s.paths.root.join("instances");
        fs::rename(&root, s.paths.root.join("fora")).unwrap();
        std::os::unix::fs::symlink("/nao-montado/instancias", &root).unwrap();
        s.clean();
        assert!(s.has("versions/2.0") && s.has(&stored));

        // Uma versão em uso com a descrição danificada.
        let s = setup();
        s.put("versions/2.0/2.0.json", "{");
        s.clean();
        assert!(s.has("versions/1.0") && s.has("runtimes/java-velho"));

        // Pastas que apontam para outro lugar.
        let s = setup();
        let real = s.paths.root.join("de-outro-launcher");
        fs::rename(s.paths.assets(), &real).unwrap();
        std::os::unix::fs::symlink(&real, s.paths.assets()).unwrap();
        s.clean();
        assert!(s.has("assets/indexes/velho.json") && !s.has("versions/1.0"));
    }

    #[test]
    fn counts_only_the_space_that_comes_back() {
        let dir = tempfile::tempdir().unwrap();
        let (one, two) = (dir.path().join("1"), dir.path().join("2"));
        write(&one, b"12345").unwrap();
        fs::hard_link(&one, &two).unwrap();
        assert_eq!(freed(std::slice::from_ref(&one)), 0);
        assert_eq!(freed(&[one, two]), 5);
    }
}
