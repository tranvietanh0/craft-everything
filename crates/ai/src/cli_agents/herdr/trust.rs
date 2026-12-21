//! Trusting a folder for Claude Code in herdr: Claude Code's "Do you trust this folder?" answer,
//! kept in its global config, so a herdr run in that folder goes on instead of stopping at the
//! dialog. The desktop app's `claude_trust_folder` tool ([`specs`]) and the Discord bot's port
//! trust (`PRETRUST_PORTS`) both write through [`grant`].
//!
//! Claude Code 2.1.332 keeps the answer in its global config, `<profile>/.claude.json`, as
//! `projects["<folder>"].hasTrustDialogAccepted = true`, the folder in Windows form with forward
//! slashes (`C:/Projects/ports/app/project`). Only that one key of that one folder is changed; the
//! file must exist and parse, and is replaced atomically. The rest of the file keeps its values,
//! but serde_json (without its `preserve_order` feature, which this workspace doesn't enable)
//! writes the keys sorted and with its own spacing. Claude Code may write the file at the same
//! time: it is read again right before the write, and a change seen then is edited again; what
//! remains is the moment between that read and the rename, and a running Claude Code that later
//! writes its own copy over ours (docs/claude-code.md, "Trust").

use super::paths::Host;
use craft_anything_engine::tool::{Ctx, Effects, Requires, ToolOutput, ToolSpec, Toolset, parse_params, schema_of};
use craft_anything_evidence::{ErrorCode, ToolError};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};

/// The key Claude Code records a folder's trust under, in `projects["<folder>"]`.
pub const TRUST_KEY: &str = "hasTrustDialogAccepted";
/// How many times a write is retried when the file changed while it was being edited.
const ATTEMPTS: usize = 3;
/// Overrides Claude Code's global config path (a Windows path is mapped in WSL).
const CONFIG_VAR: &str = "CLAUDE_CONFIG_JSON";

/// How the error starts when a herdr run stops at Claude Code's trust dialog; the folder follows,
/// then [`ASKS_SUFFIX`]. [`asked_folder`] reads the folder back, so the app can offer to trust it.
pub const ASKS_PREFIX: &str = "Claude Code is asking to trust ";
pub const ASKS_SUFFIX: &str = " in herdr (workspace ";

/// The folder a trust-dialog error names, when `message` is one.
pub fn asked_folder(message: &str) -> Option<&str> {
    let rest = message.strip_prefix(ASKS_PREFIX)?;
    let end = rest.find(ASKS_SUFFIX)?;
    Some(&rest[..end]).filter(|f| !f.is_empty())
}

/// What a grant did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Granted {
    /// The folder is trusted now.
    Added,
    /// Claude Code already trusted it; the file wasn't written.
    AlreadyTrusted,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrustError {
    ConfigMissing(String),
    ConfigUnparseable { path: String, reason: String },
    ConfigShape { path: String, reason: String },
    NoHome,
    Io { path: String, reason: String },
    Busy(String),
}

impl std::fmt::Display for TrustError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ConfigMissing(path) => {
                write!(f, "Claude Code's config {path} doesn't exist; it is never created here (start Claude Code once on that computer)")
            }
            Self::ConfigUnparseable { path, reason } => write!(f, "Claude Code's config {path} can't be read as JSON ({reason}); it was left unchanged"),
            Self::ConfigShape { path, reason } => write!(f, "Claude Code's config {path} isn't shaped as expected ({reason}); it was left unchanged"),
            Self::NoHome => write!(f, "Claude Code's home folder wasn't found; set {CONFIG_VAR} to its .claude.json"),
            Self::Io { path, reason } => write!(f, "couldn't write {path}: {reason}"),
            Self::Busy(path) => write!(f, "{path} kept changing while it was being edited; try again"),
        }
    }
}

impl std::error::Error for TrustError {}

/// `folder` as Claude Code keys it in `projects`: the path its side sees, with forward slashes
/// when that side is Windows (Claude Code turns `\` into `/` there).
pub fn trust_key(host: &Host, folder: &Path) -> String {
    let agent = host.to_agent(folder);
    if matches!(host, Host::Wsl { .. }) || cfg!(windows) { agent.replace('\\', "/") } else { agent }
}

/// Claude Code's global config: `explicit` when given, else `.claude.json` in the home folder of
/// the account herdr runs Claude Code under.
pub fn config_path(explicit: Option<&Path>, host: &Host) -> Result<PathBuf, TrustError> {
    if let Some(path) = explicit {
        return Ok(host.from_agent(&path.display().to_string()));
    }
    super::agent_home(host).map(|home| home.join(".claude.json")).ok_or(TrustError::NoHome)
}

/// Trusts `folder` in Claude Code's config (`explicit`, else the default one, see
/// [`config_path`]). Gives the key the folder has in that config and what was done.
pub fn trust_folder(folder: &Path, explicit: Option<&Path>, host: &Host) -> Result<(String, Granted), TrustError> {
    let key = trust_key(host, folder);
    let config = config_path(explicit, host)?;
    grant(&config, &key).map(|granted| (key, granted))
}

/// Sets `projects[key].hasTrustDialogAccepted = true` in the config at `config`. The file is read
/// again right before the write; when it changed, the edit is made again on what it holds now.
pub fn grant(config: &Path, key: &str) -> Result<Granted, TrustError> {
    let shown = config.display().to_string();
    let mut before = read(config)?;
    for _ in 0..ATTEMPTS {
        let Some(edited) = with_trust(&before, key, &shown)? else {
            return Ok(Granted::AlreadyTrusted);
        };
        let now = read(config)?;
        if now != before {
            before = now;
            continue;
        }
        craft_anything_platform::fs::write_atomic(config, &edited).map_err(|e| TrustError::Io { path: shown.clone(), reason: e.message })?;
        return Ok(Granted::Added);
    }
    Err(TrustError::Busy(shown))
}

fn read(config: &Path) -> Result<Vec<u8>, TrustError> {
    std::fs::read(config).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => TrustError::ConfigMissing(config.display().to_string()),
        _ => TrustError::Io { path: config.display().to_string(), reason: e.to_string() },
    })
}

/// The config `bytes` with the folder `key` trusted; `None` when it already is. Nothing but that
/// key of that folder changes value; a folder without an entry gets one holding only that key, as
/// Claude Code's own runner writes it.
pub fn with_trust(bytes: &[u8], key: &str, shown: &str) -> Result<Option<Vec<u8>>, TrustError> {
    let shape = |reason: &str| TrustError::ConfigShape { path: shown.to_owned(), reason: reason.to_owned() };
    let mut root: Value = serde_json::from_slice(bytes).map_err(|e| TrustError::ConfigUnparseable { path: shown.to_owned(), reason: e.to_string() })?;
    let top = root.as_object_mut().ok_or_else(|| shape("not a JSON object"))?;
    let projects = top.entry("projects").or_insert_with(|| Value::Object(Map::new())).as_object_mut().ok_or_else(|| shape("`projects` isn't an object"))?;
    let entry = projects.entry(key).or_insert_with(|| Value::Object(Map::new())).as_object_mut().ok_or_else(|| shape("the folder's entry isn't an object"))?;
    if entry.get(TRUST_KEY) == Some(&Value::Bool(true)) {
        return Ok(None);
    }
    entry.insert(TRUST_KEY.to_owned(), Value::Bool(true));
    let mut out = serde_json::to_vec_pretty(&root).map_err(|e| shape(&e.to_string()))?;
    if bytes.ends_with(b"\n") {
        out.push(b'\n');
    }
    Ok(Some(out))
}

/// Whether `folder` is `project` or a folder inside it, compared by path components (case
/// ignored on Windows). Nothing is resolved on disk, and `..` never counts as inside.
pub fn inside(project: &Path, folder: &Path) -> bool {
    use std::path::Component;
    let parts = |p: &Path| -> Option<Vec<String>> {
        p.components()
            .filter(|c| !matches!(c, Component::CurDir))
            .map(|c| match c {
                Component::ParentDir => None,
                c => {
                    let s = c.as_os_str().to_string_lossy().replace('\\', "/");
                    Some(if cfg!(windows) { s.to_ascii_lowercase() } else { s })
                }
            })
            .collect()
    };
    match (parts(project), parts(folder)) {
        (Some(p), Some(f)) => f.len() >= p.len() && f[..p.len()] == p[..],
        _ => false,
    }
}

/// The tools this module adds to the engine: trusting the open project's folder for Claude Code.
pub fn specs() -> Vec<ToolSpec> {
    vec![ToolSpec {
        id: "project_folder_trust",
        title: "Trust a folder for Claude Code",
        summary: "Answer Claude Code's \"Do you trust this folder?\" for a project's folder (`folder` may name a folder inside it, where a herdr run started; any folder outside the project is refused), so a herdr run there goes on instead of stopping at that dialog. It writes Claude Code's global config and lets the project's own Claude Code settings and hooks run, so it needs consent. Returns the key it was recorded under and whether it was added or already there.",
        beginner: "Trusts this project's folder for Claude Code.",
        toolset: Toolset::Projects,
        effects: Effects::WRITES_FILESYSTEM.union(Effects::EXECUTES_FOREIGN_CODE),
        requires: Requires::Nothing,
        input_schema: schema_of::<TrustParams>,
        run: claude_trust_folder,
    }]
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TrustParams {
    /// The project's folder.
    pub project: PathBuf,
    /// The folder to trust: the project's folder (the default), or a folder inside it, as a herdr
    /// run named it. A folder outside the project is refused.
    #[serde(default)]
    pub folder: Option<String>,
}

fn claude_trust_folder(_ctx: &mut Ctx<'_>, params: Value) -> Result<ToolOutput, ToolError> {
    let p: TrustParams = parse_params(params)?;
    let project = craft_anything_engine::workspace::Workspace::open(&p.project)?.root;
    let folder = match p.folder.as_deref().map(str::trim).filter(|f| !f.is_empty()) {
        None => project,
        Some(asked) if inside(&project, Path::new(asked)) => PathBuf::from(asked),
        Some(asked) => {
            return Err(ToolError::invalid(format!("{asked} isn't inside the project's folder."))
                .with_remediation(format!("Trust {} or a folder inside it.", project.display())));
        }
    };
    if !folder.is_dir() {
        return Err(ToolError::invalid(format!("{} isn't a folder.", folder.display())));
    }
    let explicit = std::env::var_os(CONFIG_VAR).map(PathBuf::from);
    let (key, granted) = trust_folder(&folder, explicit.as_deref(), &Host::current())
        .map_err(|e| ToolError::new(ErrorCode::BadSettings, e.to_string()).with_remediation("Start Claude Code once on this computer, then try again."))?;
    Ok(ToolOutput::Value(json!({"folder": key, "added": granted == Granted::Added})))
}

#[cfg(test)]
#[path = "trust_tests.rs"]
mod tests;
