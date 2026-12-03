//! Resolve Check's XDG paths without creating them.

use std::{
    ffi::OsString,
    path::{Path, PathBuf},
};

#[derive(Debug, PartialEq, Eq)]
pub struct Directories {
    pub config: Option<PathBuf>,
    pub data: Option<PathBuf>,
    pub cache: Option<PathBuf>,
    pub state: Option<PathBuf>,
}

impl Directories {
    pub fn from_env() -> Self {
        Self::resolve(std::env::home_dir().as_deref(), |key| std::env::var_os(key))
    }

    pub fn plugins(&self) -> Option<PathBuf> {
        self.data
            .as_ref()
            .map(|directory| directory.join("plugins"))
    }

    fn resolve(home: Option<&Path>, lookup: impl Fn(&str) -> Option<OsString>) -> Self {
        let home = home.filter(|path| path.is_absolute());
        let resolve = |variable, default| {
            lookup(variable)
                .map(PathBuf::from)
                .filter(|path| path.is_absolute())
                .or_else(|| home.map(|path| path.join(default)))
                .map(|path| path.join("check"))
        };
        Self {
            config: resolve("XDG_CONFIG_HOME", ".config"),
            data: resolve("XDG_DATA_HOME", ".local/share"),
            cache: resolve("XDG_CACHE_HOME", ".cache"),
            state: resolve("XDG_STATE_HOME", ".local/state"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_all_standard_fallbacks() {
        let home = tempfile::tempdir().unwrap();
        let paths = Directories::resolve(Some(home.path()), |_| None);
        assert_eq!(paths.config, Some(home.path().join(".config/check")));
        assert_eq!(paths.data, Some(home.path().join(".local/share/check")));
        assert_eq!(paths.cache, Some(home.path().join(".cache/check")));
        assert_eq!(paths.state, Some(home.path().join(".local/state/check")));
        assert_eq!(
            paths.plugins(),
            Some(home.path().join(".local/share/check/plugins"))
        );
        assert_eq!(std::fs::read_dir(home.path()).unwrap().count(), 0);
    }

    #[test]
    fn accepts_absolute_overrides_and_ignores_empty_and_relative_values() {
        let home = tempfile::tempdir().unwrap();
        let data = home.path().join("custom data");
        let state = home.path().join("custom state");
        let paths = Directories::resolve(Some(home.path()), |key| match key {
            "XDG_CONFIG_HOME" => Some("".into()),
            "XDG_CACHE_HOME" => Some("relative/cache".into()),
            "XDG_DATA_HOME" => Some(data.clone().into_os_string()),
            "XDG_STATE_HOME" => Some(state.clone().into_os_string()),
            _ => None,
        });
        assert_eq!(paths.config, Some(home.path().join(".config/check")));
        assert_eq!(paths.cache, Some(home.path().join(".cache/check")));
        assert_eq!(paths.state, Some(state.join("check")));
        assert_eq!(paths.plugins(), Some(data.join("check/plugins")));
    }

    #[test]
    fn missing_home_does_not_discard_valid_overrides() {
        let data = tempfile::tempdir().unwrap();
        for home in [None, Some(Path::new("relative-home"))] {
            let paths = Directories::resolve(home, |key| {
                (key == "XDG_DATA_HOME").then(|| data.path().as_os_str().to_owned())
            });
            assert_eq!(paths.config, None);
            assert_eq!(paths.cache, None);
            assert_eq!(paths.state, None);
            assert_eq!(paths.plugins(), Some(data.path().join("check/plugins")));
        }
    }
}
