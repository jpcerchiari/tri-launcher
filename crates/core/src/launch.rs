//! Monta a linha de comando e abre o jogo.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    process::Stdio,
};

use tokio::process::{Child, Command};

use crate::{
    Error, Result,
    error::IoContext,
    install::{Installed, blocking, link_or_copy},
    outside,
    paths::Paths,
    places::{Join, split_address},
    version::flatten,
};

/// Dados da conta exigidos pelo jogo. `Debug` não mostra o token.
#[derive(Clone)]
pub struct Session {
    pub username: String,
    pub uuid: String,
    pub access_token: String,
    pub xuid: String,
}

impl std::fmt::Debug for Session {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Session")
            .field("username", &self.username)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, Default)]
pub struct Options {
    pub game_dir: PathBuf,
    /// RAM máxima em MB; sem valor, usa o padrão da versão.
    pub memory_mb: Option<u32>,
    /// Substituem os argumentos padrão da versão, como no launcher oficial.
    pub jvm_args: Vec<String>,
    pub demo: bool,
    /// Entra direto em um mundo ou servidor.
    pub join: Option<Join>,
}

/// Argumentos do Java, da classe principal e do jogo, nessa ordem.
pub fn arguments(
    installed: &Installed,
    paths: &Paths,
    session: &Session,
    options: &Options,
) -> Vec<String> {
    let version = &installed.version;
    let (world, server) = match &options.join {
        Some(Join::World(folder)) => (folder.as_str(), ""),
        Some(Join::Server(address)) => ("", address.as_str()),
        // O túnel já virou um servidor.
        Some(Join::Friend(_)) | None => ("", ""),
    };
    let mut features = Vec::new();
    if options.demo {
        features.push("is_demo_user");
    }
    if !world.is_empty() {
        features.push("is_quick_play_singleplayer");
    }
    if !server.is_empty() {
        features.push("is_quick_play_multiplayer");
    }
    let features = features.as_slice();
    let text = |path: &Path| path.to_string_lossy().into_owned();
    let classpath = installed
        .classpath
        .iter()
        .map(|path| text(path))
        .collect::<Vec<_>>()
        .join(":");
    let assets = paths.assets();
    let values = HashMap::from([
        ("auth_player_name", session.username.clone()),
        ("auth_uuid", session.uuid.clone()),
        ("auth_access_token", session.access_token.clone()),
        (
            "auth_session",
            format!("token:{}:{}", session.access_token, session.uuid),
        ),
        ("auth_xuid", session.xuid.clone()),
        ("clientid", String::new()),
        ("user_type", "msa".to_owned()),
        ("user_properties", "{}".to_owned()),
        ("version_name", version.id.clone()),
        ("version_type", version.kind.clone()),
        ("game_directory", text(&options.game_dir)),
        ("assets_root", text(&assets)),
        (
            "game_assets",
            text(installed.legacy_assets.as_deref().unwrap_or(&assets)),
        ),
        ("assets_index_name", installed.assets_index.clone()),
        ("natives_directory", text(&installed.natives)),
        ("library_directory", text(&paths.libraries())),
        ("classpath_separator", ":".to_owned()),
        ("classpath", classpath),
        ("quickPlaySingleplayer", world.to_owned()),
        ("quickPlayMultiplayer", server.to_owned()),
        ("launcher_name", "tri-launcher".to_owned()),
        ("launcher_version", env!("CARGO_PKG_VERSION").to_owned()),
    ]);
    let fill = |arg: &str| substitute(arg, &values);

    let mut out = Vec::new();
    if options.jvm_args.is_empty() {
        if let Some(args) = &version.arguments {
            out.extend(
                flatten(&args.default_user_jvm, features)
                    .into_iter()
                    .map(fill),
            );
        }
    } else {
        out.extend(options.jvm_args.iter().cloned());
    }
    if let Some(memory) = options.memory_mb {
        out.push(format!("-Xmx{memory}M"));
    }
    match &version.arguments {
        Some(args) if !args.jvm.is_empty() => {
            out.extend(flatten(&args.jvm, features).into_iter().map(fill));
        }
        _ => out.extend(
            [
                "-Djava.library.path=${natives_directory}",
                "-Dminecraft.launcher.brand=${launcher_name}",
                "-Dminecraft.launcher.version=${launcher_version}",
                "-cp",
                "${classpath}",
            ]
            .map(fill),
        ),
    }
    if let (Some(path), Some(client)) = (
        &installed.log_config,
        version.logging.as_ref().and_then(|l| l.client.as_ref()),
    ) {
        out.push(client.argument.replace("${path}", &text(path)));
    }
    out.push(version.main_class.clone());
    if let Some(legacy) = &version.minecraft_arguments {
        // Separa antes de substituir: nomes de pasta podem ter espaços.
        out.extend(legacy.split_whitespace().map(fill));
        if options.demo {
            out.push("--demo".to_owned());
        }
    }
    if let Some(args) = &version.arguments {
        out.extend(flatten(&args.game, features).into_iter().map(fill));
    }
    // Antes da 1.20 havia só a entrada direta em servidores.
    let named = out.iter().any(|arg| arg == "--username");
    if !server.is_empty() && named && !out.iter().any(|arg| arg == "--quickPlayMultiplayer") {
        let (host, port) = split_address(server);
        out.extend([
            "--server".to_owned(),
            host,
            "--port".to_owned(),
            port.to_string(),
        ]);
    }
    out
}

pub async fn launch(
    installed: &Installed,
    paths: &Paths,
    session: &Session,
    options: &Options,
) -> Result<Child> {
    // O LWJGL 2 lê os monitores pelo `xrandr` e fecha sem ele.
    if installed.version.uses_lwjgl2() && !in_path("xrandr") {
        return Err(Error::MissingXrandr);
    }
    let game_dir = &options.game_dir;
    tokio::fs::create_dir_all(game_dir).await.at(game_dir)?;
    if let (true, Some(source)) = (installed.map_to_resources, &installed.legacy_assets) {
        let (source, target) = (source.clone(), game_dir.join("resources"));
        blocking(move || copy_tree(&source, &target)).await?;
    }
    let mut command = Command::from(outside::command(&installed.java));
    if !utf8_system() {
        // Sem isso, o Java não abre pastas com acentos.
        command.env("LC_ALL", "C.UTF-8");
    }
    command
        .args(arguments(installed, paths, session, options))
        .current_dir(game_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .at(&installed.java)
}

/// Se o sistema usa UTF-8, pela primeira variável que o define.
fn utf8_system() -> bool {
    ["LC_ALL", "LC_CTYPE", "LANG"]
        .iter()
        .find_map(|name| std::env::var(name).ok().filter(|value| !value.is_empty()))
        .is_some_and(|value| {
            let value = value.to_lowercase();
            value.contains("utf-8") || value.contains("utf8")
        })
}

pub(crate) fn in_path(program: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|path| std::env::split_paths(&path).any(|dir| dir.join(program).is_file()))
}

fn copy_tree(source: &Path, target: &Path) -> Result<()> {
    for entry in std::fs::read_dir(source).at(source)? {
        let path = entry.at(source)?.path();
        let destination = target.join(path.file_name().unwrap_or_default());
        if path.is_dir() {
            copy_tree(&path, &destination)?;
        } else {
            link_or_copy(&path, &destination)?;
        }
    }
    Ok(())
}

/// Troca `${nome}` uma única vez, sem reinterpretar os valores inseridos.
fn substitute(template: &str, values: &HashMap<&str, String>) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(start) = rest.find("${") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        match after
            .find('}')
            .and_then(|end| Some((end, values.get(&after[..end])?)))
        {
            Some((end, value)) => {
                out.push_str(value);
                rest = &after[end + 1..];
            }
            None => {
                out.push_str("${");
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::version::Version;

    fn build(version: &str, options: &Options) -> Vec<String> {
        let version: Version = serde_json::from_str(version).unwrap();
        let installed = Installed {
            minecraft: "1.8.9".into(),
            version,
            java: "java".into(),
            classpath: vec!["/d/a.jar".into(), "/d/b.jar".into()],
            natives: "/d/n".into(),
            assets_index: "1".into(),
            legacy_assets: None,
            map_to_resources: false,
            log_config: None,
        };
        let session = Session {
            username: "Jogador".into(),
            uuid: "id".into(),
            access_token: "segredo".into(),
            xuid: String::new(),
        };
        assert!(!format!("{session:?}").contains("segredo"));
        arguments(&installed, &Paths::new("/d"), &session, options)
    }

    #[test]
    fn legacy_version_keeps_directories_with_spaces_together() {
        let args = build(
            r#"{"id":"1.8.9","type":"release","mainClass":"Main","libraries":[],
                "minecraftArguments":"--username ${auth_player_name} --gameDir ${game_directory}"}"#,
            &Options {
                game_dir: "/jogos/minha instância".into(),
                memory_mb: Some(2048),
                ..Options::default()
            },
        );
        assert_eq!(
            args,
            [
                "-Xmx2048M",
                "-Djava.library.path=/d/n",
                "-Dminecraft.launcher.brand=tri-launcher",
                concat!("-Dminecraft.launcher.version=", env!("CARGO_PKG_VERSION")),
                "-cp",
                "/d/a.jar:/d/b.jar",
                "Main",
                "--username",
                "Jogador",
                "--gameDir",
                "/jogos/minha instância",
            ]
        );
    }

    #[test]
    fn custom_jvm_arguments_replace_the_defaults() {
        let json = r#"{"id":"x","mainClass":"Main","libraries":[],"arguments":
            {"default-user-jvm":[{"value":["-XX:+UseZGC"]}],"jvm":["-cp","${classpath}"],"game":[]}}"#;
        assert_eq!(build(json, &Options::default())[0], "-XX:+UseZGC");
        let custom = Options {
            jvm_args: vec!["-XX:+UseG1GC".into()],
            ..Options::default()
        };
        assert_eq!(build(json, &custom)[..2], ["-XX:+UseG1GC", "-cp"]);
    }

    #[test]
    fn opens_straight_into_a_server_or_world() {
        let join = |join| Options {
            join: Some(join),
            ..Options::default()
        };
        let server = join(Join::Server("Play.Exemplo.com:25570".into()));
        let world = join(Join::World("meu mundo".into()));
        let old = r#"{"id":"1.8.9","mainClass":"Main","libraries":[],
            "minecraftArguments":"--username ${auth_player_name}"}"#;
        assert!(build(old, &server).ends_with(&[
            "--server".into(),
            "play.exemplo.com".into(),
            "--port".into(),
            "25570".into()
        ]));
        assert!(build(old, &world).ends_with(&["--username".into(), "Jogador".into()]));
        let new = r#"{"id":"1.21","mainClass":"Main","libraries":[],"arguments":{"jvm":["-cp"],"game":[
            "--username","${auth_player_name}",
            {"rules":[{"action":"allow","features":{"is_quick_play_singleplayer":true}}],
             "value":["--quickPlaySingleplayer","${quickPlaySingleplayer}"]},
            {"rules":[{"action":"allow","features":{"is_quick_play_multiplayer":true}}],
             "value":["--quickPlayMultiplayer","${quickPlayMultiplayer}"]}]}}"#;
        let end = |option: &str, value: &str| ["Jogador".into(), option.into(), value.into()];
        assert!(build(new, &world).ends_with(&end("--quickPlaySingleplayer", "meu mundo")));
        assert!(
            build(new, &server).ends_with(&end("--quickPlayMultiplayer", "Play.Exemplo.com:25570"))
        );
    }

    #[test]
    fn substitution_does_not_reinterpret_values() {
        let values = HashMap::from([("a", "${b}".to_owned()), ("b", "x".to_owned())]);
        assert_eq!(substitute("${a}-${b}-${c}", &values), "${b}-x-${c}");
    }
}
