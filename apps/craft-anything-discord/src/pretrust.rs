//! Trusting a port's project folder for Claude Code in herdr before its build (opt-in with
//! `PRETRUST_PORTS=1`). Claude Code asks "Do you trust this folder?" the first time it starts in a
//! folder, and its lookup of an earlier answer stops at the root of the git repository the folder
//! is in, so with `GITHUB_OWNER` set (each port's project a repository of its own) trusting
//! `PORTS_ROOT` once doesn't cover a new port. With the flag on, the bot records the answer for
//! the project folders it made itself, and nothing else: the folder must be `PORTS_ROOT/<slug>/project`
//! of a port with `bot.json`, checked after following every link. The config write itself is
//! [`craft_anything_ai::cli_agents::herdr::trust`] (shared with the desktop app's trust tool).
//! The herdr adapter itself still never answers the dialog.

use crate::state::PortState;
use craft_anything_ai::cli_agents::herdr::{self, paths::Host, trust};
use std::path::{Component, Path, PathBuf};

/// The port's project folder's name inside `PORTS_ROOT/<slug>`.
const PROJECT_DIR: &str = "project";

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TrustError {
    #[error("{0} contains `..`; only a port's own folder is trusted")]
    ParentDir(String),
    #[error("couldn't resolve {path}: {reason}")]
    Resolve { path: String, reason: String },
    #[error("{folder} isn't a port folder directly inside PORTS_ROOT ({root})")]
    Outside { folder: String, root: String },
    #[error("{0} has no bot.json: the bot didn't make this port")]
    NotOurPort(String),
    #[error(transparent)]
    Trust(#[from] trust::TrustError),
}

/// Whether `backend` (`CRAFT_BACKEND`) is Claude Code in herdr, the only backend this applies to.
pub fn uses_herdr(backend: Option<&str>) -> bool {
    backend.map(str::trim).is_some_and(|b| b.eq_ignore_ascii_case(herdr::DISPLAY) || b.eq_ignore_ascii_case(herdr::ID))
}

/// With the flag on and the backend Claude Code in herdr, trusts the project folder of the port in
/// `port_dir` ([`port_project`]) in Claude Code's config (`config_override`, else the default one);
/// `None` when off. Gives the folder as Claude Code knows it and what was done.
pub fn maybe_pretrust(
    enabled: bool,
    backend: Option<&str>,
    ports_root: &Path,
    port_dir: &Path,
    config_override: Option<&Path>,
    host: &Host,
) -> Result<Option<(String, trust::Granted)>, TrustError> {
    if !enabled || !uses_herdr(backend) {
        return Ok(None);
    }
    let project = port_project(ports_root, port_dir)?;
    trust::trust_folder(&project, config_override, host).map(Some).map_err(TrustError::from)
}

/// The project folder of the port in `port_dir`, every link followed, after checking that the port
/// folder is directly inside `ports_root` (also resolved; not `ports_root` itself), holds the
/// bot's `bot.json`, and that its `project` folder (made when it doesn't exist yet, as the build
/// would) resolves to inside it. A path with `..` is refused before anything is resolved.
pub fn port_project(ports_root: &Path, port_dir: &Path) -> Result<PathBuf, TrustError> {
    for path in [ports_root, port_dir] {
        if path.components().any(|c| matches!(c, Component::ParentDir)) {
            return Err(TrustError::ParentDir(path.display().to_string()));
        }
    }
    let root = resolve(ports_root)?;
    let port = resolve(port_dir)?;
    if port.parent() != Some(root.as_path()) {
        return Err(TrustError::Outside { folder: port.display().to_string(), root: root.display().to_string() });
    }
    if !PortState::path(&port).is_file() {
        return Err(TrustError::NotOurPort(port.display().to_string()));
    }
    let wanted = port.join(PROJECT_DIR);
    match std::fs::create_dir(&wanted) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(e) => return Err(TrustError::Resolve { path: wanted.display().to_string(), reason: e.to_string() }),
    }
    let project = resolve(&wanted)?;
    if project.parent() != Some(port.as_path()) || !project.is_dir() {
        return Err(TrustError::Outside { folder: project.display().to_string(), root: root.display().to_string() });
    }
    Ok(project)
}

fn resolve(path: &Path) -> Result<PathBuf, TrustError> {
    std::fs::canonicalize(path).map_err(|e| TrustError::Resolve { path: path.display().to_string(), reason: e.to_string() })
}

#[cfg(test)]
#[path = "pretrust_tests.rs"]
mod tests;
