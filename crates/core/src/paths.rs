use std::path::{Component, Path, PathBuf};

use crate::{Error, Result};

/// Pastas compartilhadas por todas as instâncias.
#[derive(Debug, Clone)]
pub struct Paths {
    pub root: PathBuf,
}

impl Paths {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }
    pub fn version_dir(&self, id: &str) -> Result<PathBuf> {
        safe_join(&self.root.join("versions"), id)
    }
    pub fn libraries(&self) -> PathBuf {
        self.root.join("libraries")
    }
    pub fn assets(&self) -> PathBuf {
        self.root.join("assets")
    }
    pub fn runtimes(&self) -> PathBuf {
        self.root.join("runtimes")
    }
}

/// Junta um caminho vindo da rede, recusando os que sairiam de `base`.
pub fn safe_join(base: &Path, relative: &str) -> Result<PathBuf> {
    let path = Path::new(relative);
    let ok = !relative.is_empty()
        && path
            .components()
            .all(|part| matches!(part, Component::Normal(_)));
    ok.then(|| base.join(path))
        .ok_or_else(|| Error::UnsafePath(relative.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_paths_that_escape() {
        let base = Path::new("/base");
        assert_eq!(
            safe_join(base, "a/b.jar").unwrap(),
            Path::new("/base/a/b.jar")
        );
        for bad in ["", "../x", "a/../../x", "/etc/passwd"] {
            assert!(safe_join(base, bad).is_err(), "{bad}");
        }
    }
}
