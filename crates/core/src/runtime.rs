//! Java distribuído pela Mojang, na versão que cada Minecraft pede.

use std::{collections::HashMap, path::PathBuf};

use serde::Deserialize;
use tokio::fs;

use crate::{
    Error, Result,
    download::{Check, Downloader, Job, Progress},
    error::IoContext,
    paths::{Paths, safe_join},
    version::RemoteFile,
};

const INDEX_URL: &str = "https://launchermeta.mojang.com/v1/products/java-runtime/2ec0cc96c44e5a76b9c8b7c39df7210883d12871/all.json";

#[derive(Deserialize)]
struct Runtime {
    manifest: RemoteFile,
}

#[derive(Deserialize)]
struct Files {
    files: HashMap<String, Entry>,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
enum Entry {
    Directory,
    File {
        #[serde(default)]
        executable: bool,
        downloads: Downloads,
    },
    Link {
        target: String,
    },
}

#[derive(Deserialize)]
struct Downloads {
    raw: RemoteFile,
}

/// Instala o Java pedido, se faltar, e devolve o caminho do executável.
pub async fn ensure(
    downloader: &Downloader,
    paths: &Paths,
    component: &str,
    check: Check,
    on_progress: &(dyn Fn(Progress) + Sync),
) -> Result<PathBuf> {
    let dir = safe_join(&paths.runtimes(), component)?;
    let java = dir.join("bin/java");
    let marker = dir.join(".completo");
    if check == Check::Size && fs::try_exists(&marker).await.at(&marker)? {
        return Ok(java);
    }

    let platform = match std::env::consts::ARCH {
        "x86_64" => "linux",
        "x86" => "linux-i386",
        _ => return Err(Error::NoRuntime(component.to_owned())),
    };
    let index: HashMap<String, HashMap<String, Vec<Runtime>>> = downloader.json(INDEX_URL).await?;
    let runtime = index
        .get(platform)
        .and_then(|all| all.get(component)?.first())
        .ok_or_else(|| Error::NoRuntime(component.to_owned()))?;
    let files: Files = downloader.json(&runtime.manifest.url).await?;

    let mut jobs = Vec::new();
    let mut executables = Vec::new();
    let mut links = Vec::new();
    for (name, entry) in &files.files {
        let path = safe_join(&dir, name)?;
        match entry {
            Entry::Directory => fs::create_dir_all(&path).await.at(&path)?,
            Entry::File {
                executable,
                downloads,
            } => {
                if *executable {
                    executables.push(path.clone());
                }
                jobs.push(Job {
                    url: downloads.raw.url.clone(),
                    path,
                    sha1: Some(downloads.raw.sha1.clone()),
                    size: Some(downloads.raw.size),
                });
            }
            Entry::Link { target } => {
                if !link_stays_inside(name, target) {
                    return Err(Error::UnsafePath(target.clone()));
                }
                links.push((path, target));
            }
        }
    }
    downloader.all(&jobs, check, on_progress).await?;

    for path in executables {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::Permissions::from_mode(0o755);
        fs::set_permissions(&path, mode).await.at(&path)?;
    }
    for (path, target) in links {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).await.at(parent)?;
        }
        match fs::symlink(target, &path).await {
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            other => other.at(&path)?,
        }
    }
    fs::write(&marker, "").await.at(&marker)?;
    Ok(java)
}

fn link_stays_inside(name: &str, target: &str) -> bool {
    let mut depth = name.split('/').count() as i32 - 1;
    !target.starts_with('/')
        && target.split('/').all(|part| {
            match part {
                ".." => depth -= 1,
                "" | "." => {}
                _ => depth += 1,
            }
            depth >= 0
        })
}

#[cfg(test)]
mod tests {
    use super::link_stays_inside;

    #[test]
    fn links_cannot_leave_the_runtime() {
        assert!(link_stays_inside("legal/a/LICENSE", "../b/LICENSE"));
        assert!(link_stays_inside("bin/x", "../lib/x"));
        assert!(!link_stays_inside("bin/x", "../../x"));
        assert!(!link_stays_inside("x", "/etc/passwd"));
    }
}
