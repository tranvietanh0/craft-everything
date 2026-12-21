//! The Discord porter bot's env file, read by the desktop app and the CLI as well as by the bot:
//! the `KEY=VALUE` format, where the file is, and the folder a mirrored project is registered in
//! (docs/discord-bot.md). Only the keys named here are used; the token and other secrets are never
//! logged or returned from this module.

use crate::wsl::{is_windows_path, linux_to_windows, windows_to_linux};
use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};

/// Names the env file location override.
pub const ENV_FILE_VAR: &str = "CRAFT_DISCORD_ENV";
/// The WSL distro whose folders a Windows app reads when the bot's paths are Linux paths.
pub const DISTRO_KEY: &str = "CRAFT_DISCORD_WSL_DISTRO";

/// A line of the env file that is not `KEY=VALUE`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnvError {
    pub line: usize,
}

impl fmt::Display for EnvError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {} of the env file is not KEY=VALUE", self.line)
    }
}

impl std::error::Error for EnvError {}

/// Where the env file is: the `CRAFT_DISCORD_ENV` override, else `<home>/.config/craft-discord/.env`.
pub fn env_file_path(explicit: Option<&str>, home: Option<&Path>) -> Result<PathBuf, String> {
    if let Some(path) = explicit.map(str::trim).filter(|p| !p.is_empty()) {
        return Ok(PathBuf::from(path));
    }
    let home = home.ok_or_else(|| format!("no env file path: set {ENV_FILE_VAR} or HOME"))?;
    Ok(home.join(".config").join("craft-discord").join(".env"))
}

/// The env file's home folder on this system (`HOME`, else the Windows profile).
pub fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).filter(|h| !h.is_empty()).map(PathBuf::from)
}

/// Parses the env file text. Blank lines and `#` comments are skipped; any other line must be
/// `KEY=VALUE`, where `export ` and matching quotes are allowed.
pub fn parse_env(text: &str) -> Result<BTreeMap<String, String>, EnvError> {
    let mut map = BTreeMap::new();
    for (index, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let line = line.strip_prefix("export ").map_or(line, str::trim_start);
        let bad = EnvError { line: index + 1 };
        let (key, value) = line.split_once('=').ok_or_else(|| bad.clone())?;
        let key = key.trim();
        if key.is_empty() {
            return Err(bad);
        }
        map.insert(key.to_owned(), unquote(value.trim()).to_owned());
    }
    Ok(map)
}

fn unquote(value: &str) -> &str {
    for quote in ['"', '\''] {
        if let Some(inner) = value.strip_prefix(quote).and_then(|v| v.strip_suffix(quote)) {
            return inner;
        }
    }
    value
}

/// The env file's values. `Ok(None)` when there is no file; a file that can't be read or parsed is
/// an error that names it.
pub fn read_env_file(path: &Path) -> Result<Option<BTreeMap<String, String>>, String> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("couldn't read {}: {e}", path.display())),
    };
    parse_env(&text).map(Some).map_err(|e| format!("{}: {e}", path.display()))
}

/// Whether the bot mirrors the projects the desktop app makes (`MIRROR_APP_PROJECTS=1`).
pub fn mirror_on(env: &BTreeMap<String, String>) -> bool {
    env.get("MIRROR_APP_PROJECTS").is_some_and(|v| v.trim() == "1")
}

/// A path from the bot's env file as this system reads it. A Windows path (`C:\…`, `/mnt/c/…`)
/// and a Linux path are both mapped; a Linux path inside WSL needs the distro on Windows.
/// `None` when that distro is unknown.
pub fn host_path(path: &str, distro: Option<&str>) -> Option<PathBuf> {
    let path = path.trim();
    if path.is_empty() {
        return None;
    }
    if cfg!(windows) {
        if is_windows_path(path) || path.starts_with("\\\\") {
            return Some(PathBuf::from(path));
        }
        if path.starts_with("/mnt/") {
            return Some(PathBuf::from(linux_to_windows(path, "")));
        }
        return distro.filter(|_| path.starts_with('/')).map(|d| PathBuf::from(linux_to_windows(path, d)));
    }
    if is_windows_path(path) {
        return windows_to_linux(path).map(PathBuf::from);
    }
    Some(PathBuf::from(path))
}

/// The bot's own folder, `PORTS_ROOT/.bot`, where its register, its pid file and its saved state
/// live. Err names the key that can't be read from here.
pub fn bot_dir(env: &BTreeMap<String, String>) -> Result<PathBuf, String> {
    let distro = env.get(DISTRO_KEY).map(String::as_str);
    let ports = env.get("PORTS_ROOT").map(String::as_str).unwrap_or_default();
    host_path(ports, distro).map(|root| root.join(".bot")).ok_or_else(|| unresolved("PORTS_ROOT", ports))
}

/// Where mirrored projects are registered: `MIRROR_REGISTER_DIR`, else `PORTS_ROOT/.bot/register`.
/// `Ok(None)` when mirroring is off.
pub fn register_dir(env: &BTreeMap<String, String>) -> Result<Option<PathBuf>, String> {
    if !mirror_on(env) {
        return Ok(None);
    }
    let distro = env.get(DISTRO_KEY).map(String::as_str);
    match env.get("MIRROR_REGISTER_DIR").map(|v| v.trim()).filter(|v| !v.is_empty()) {
        Some(explicit) => host_path(explicit, distro).map(Some).ok_or_else(|| unresolved("MIRROR_REGISTER_DIR", explicit)),
        None => bot_dir(env).map(|dir| Some(dir.join("register"))),
    }
}

fn unresolved(key: &str, value: &str) -> String {
    if cfg!(windows) && value.starts_with('/') {
        format!("{key} ({value}) is a Linux path: set {DISTRO_KEY} in the env file to the WSL distro's name")
    } else {
        format!("{key} ({value}) can't be read from here")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder this system reads without WSL, so these tests run the same on every host.
    const PORTS: &str = if cfg!(windows) { "C:/srv/ports" } else { "/srv/ports" };
    const REG: &str = if cfg!(windows) { "C:/srv/reg" } else { "/srv/reg" };

    fn env(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs.iter().map(|(k, v)| ((*k).to_string(), (*v).to_string())).collect()
    }

    #[test]
    fn mirroring_off_registers_nowhere() {
        let e = env(&[("PORTS_ROOT", "/srv/ports"), ("MIRROR_APP_PROJECTS", "0")]);
        assert_eq!(register_dir(&e), Ok(None));
    }

    #[test]
    fn mirroring_on_registers_under_the_ports_root() {
        let e = env(&[("PORTS_ROOT", PORTS), ("MIRROR_APP_PROJECTS", "1")]);
        assert_eq!(register_dir(&e), Ok(Some(PathBuf::from(PORTS).join(".bot").join("register"))));
    }

    #[test]
    fn an_explicit_register_folder_wins_over_the_ports_root() {
        let e = env(&[("PORTS_ROOT", PORTS), ("MIRROR_APP_PROJECTS", "1"), ("MIRROR_REGISTER_DIR", REG)]);
        assert_eq!(register_dir(&e), Ok(Some(PathBuf::from(REG))));
    }

    #[test]
    fn a_linux_path_on_windows_needs_the_distro() {
        let e = env(&[("PORTS_ROOT", "/srv/ports"), ("MIRROR_APP_PROJECTS", "1")]);
        if cfg!(windows) {
            assert!(register_dir(&e).is_err_and(|why| why.contains(DISTRO_KEY)));
        } else {
            assert!(register_dir(&e).is_ok());
        }
    }

    #[test]
    fn export_prefixes_and_quotes_are_read() -> Result<(), String> {
        let text = "# comment\nexport MIRROR_APP_PROJECTS=1\nPORTS_ROOT=\"/srv/ports\"\n";
        let map = parse_env(text).map_err(|e| e.to_string())?;
        assert_eq!(map.get("PORTS_ROOT").map(String::as_str), Some("/srv/ports"));
        assert!(mirror_on(&map));
        Ok(())
    }

    #[test]
    fn a_line_that_is_not_a_pair_names_its_line_number() {
        assert_eq!(parse_env("A=1\nnot a pair\n").err(), Some(EnvError { line: 2 }));
    }

    #[test]
    fn a_missing_file_is_none_not_an_error() -> Result<(), String> {
        let d = tempfile::tempdir().map_err(|e| e.to_string())?;
        assert_eq!(read_env_file(&d.path().join("absent.env")), Ok(None));
        Ok(())
    }
}
