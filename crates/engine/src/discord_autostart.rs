//! The Discord porter bot, for the desktop app and the CLI: where a new project is announced when
//! `CRAFT_DISCORD_REGISTER` is not set (the bot's own env file says where), and starting the bot
//! when it isn't running, so a project gets its channel without a manual step (docs/discord-bot.md,
//! "Projects made in the desktop app"). Off in a process that never calls [`enable_from_env`]:
//! nothing reads the bot's env file or starts a program then, so tests and library users never do.

use crate::settings::{self, Settings};
use craft_anything_platform::discord_env::{self, ENV_FILE_VAR};
use craft_anything_platform::discord_pid::{self, BotStatus};
use craft_anything_platform::process::Launch;
use craft_anything_platform::sync::Mutex;
use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::PoisonError;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// Names the bot's program (`craft-anything-discord`), overriding the search.
pub const BOT_PROGRAM_VAR: &str = "CRAFT_DISCORD_BOT";
/// The bot's program file name, without its platform suffix.
pub const BOT_NAME: &str = "craft-anything-discord";
/// The file the bot's output goes to, beside the settings.
pub const BOT_LOG_FILE: &str = "discord-bot.log";
/// How long a started bot is watched: one that stops before this failed to start.
const START_CHECK: Duration = Duration::from_secs(2);

static FROM_ENV: AtomicBool = AtomicBool::new(false);
static LAST: Mutex<Option<Outcome>> = Mutex::new(None);

/// What the last automatic start attempt did, for the UI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Not started, and why (auto-start off, or no bot set up in its env file).
    NotStarted {
        why: String,
    },
    AlreadyRunning {
        pid: Option<u32>,
    },
    /// Running on another system, which this one can't check or start.
    OtherSystem {
        os: String,
    },
    Started {
        pid: u32,
        log: PathBuf,
    },
    /// The program was not found, or failed to start or stopped at once. `log` is where the bot's
    /// output went, when it was started.
    Failed {
        why: String,
        log: Option<PathBuf>,
    },
}

/// The bot as the UI shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Snapshot {
    /// No bot set up for this app: no env file, or mirroring is off in it.
    NotConfigured {
        why: String,
    },
    Known(BotStatus),
    /// Its folder can't be read; the reason says why.
    Unknown {
        why: String,
    },
}

/// Turns the env-file integration on for this process. The desktop app and the CLI call it at start.
pub fn enable_from_env() {
    FROM_ENV.store(true, Ordering::Relaxed);
}

fn enabled() -> bool {
    FROM_ENV.load(Ordering::Relaxed)
}

/// The register folder for a new project: `CRAFT_DISCORD_REGISTER` when set, else the one the bot's
/// env file names (when this process enabled it). `Ok(None)` when neither applies.
pub fn register_target() -> Result<Option<PathBuf>, String> {
    let from_env = if enabled() { read_bot_env()?.map(|(_, map)| map) } else { None };
    resolve_register_dir(std::env::var_os(super::workspace::register::REGISTER_VAR).as_deref(), from_env.as_ref())
}

/// Pure form of [`register_target`]: a non-empty variable wins; otherwise the env file's register
/// folder when mirroring is on in it.
pub fn resolve_register_dir(var: Option<&OsStr>, env: Option<&BTreeMap<String, String>>) -> Result<Option<PathBuf>, String> {
    if let Some(dir) = var.filter(|v| !v.is_empty()) {
        return Ok(Some(PathBuf::from(dir)));
    }
    match env {
        Some(map) => discord_env::register_dir(map),
        None => Ok(None),
    }
}

/// The bot's env file and the values in it.
type BotEnv = (PathBuf, BTreeMap<String, String>);

/// The bot's env file and its values; `Ok(None)` when there is no file.
fn read_bot_env() -> Result<Option<BotEnv>, String> {
    let explicit = std::env::var(ENV_FILE_VAR).ok();
    let path = discord_env::env_file_path(explicit.as_deref(), discord_env::home_dir().as_deref())?;
    Ok(discord_env::read_env_file(&path)?.map(|map| (path, map)))
}

/// Starts the bot on a background thread when it is enabled and not running, and records the
/// outcome for [`last_outcome`]. Never blocks the caller and never starts a second bot.
pub fn start_in_background() {
    if !enabled() {
        return;
    }
    let spawned = std::thread::Builder::new().name("discord-bot-autostart".into()).spawn(|| {
        let outcome = ensure(&Settings::load(), &settings::config_dir().join(BOT_LOG_FILE));
        match &outcome {
            Outcome::Failed { why, .. } => log::warn!("Discord bot not started: {why}"),
            Outcome::Started { pid, .. } => log::info!("started the Discord bot (pid {pid})"),
            _ => log::debug!("Discord bot autostart: {outcome:?}"),
        }
        *LAST.lock().unwrap_or_else(PoisonError::into_inner) = Some(outcome);
    });
    if let Err(e) = spawned {
        log::warn!("couldn't start the Discord bot's autostart thread: {e}");
    }
}

/// The last automatic start attempt, if one ran in this process.
pub fn last_outcome() -> Option<Outcome> {
    LAST.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

/// Starts the bot now when it is set up, auto-start is on and it isn't running. `log` is where its
/// output goes.
pub fn ensure(settings: &Settings, log: &Path) -> Outcome {
    let (env_path, env) = match read_bot_env() {
        Ok(Some(found)) => found,
        Ok(None) => return Outcome::NotStarted { why: "no Discord bot env file (CRAFT_DISCORD_ENV, or ~/.config/craft-discord/.env)".into() },
        Err(why) => return Outcome::Failed { why, log: None },
    };
    if let Some(why) = not_started_because(&env, settings.discord_autostart) {
        return Outcome::NotStarted { why };
    }
    let bot_dir = match discord_env::bot_dir(&env) {
        Ok(dir) => dir,
        Err(why) => return Outcome::Failed { why, log: None },
    };
    let status = match discord_pid::status(&bot_dir) {
        Ok(status) => status,
        Err(why) => return Outcome::Failed { why, log: None },
    };
    if let Some(outcome) = outcome_for_status(&status) {
        return outcome;
    }
    let Some(program) = bot_program(settings) else {
        return Outcome::Failed { why: format!("{BOT_NAME} isn't next to Craft Anything or on PATH; set {BOT_PROGRAM_VAR}"), log: None };
    };
    if !program.is_file() {
        return Outcome::Failed { why: format!("the Discord bot program {} isn't a file", program.display()), log: None };
    }
    start(&program, &env_path, log)
}

/// Why auto-start shouldn't run, or `None` when it should: the setting is off, or the env file
/// doesn't turn mirroring on. Only `Some(false)` turns the setting off; unset means on.
pub fn not_started_because(env: &BTreeMap<String, String>, autostart: Option<bool>) -> Option<String> {
    if autostart == Some(false) {
        return Some("automatic start is off (settings)".into());
    }
    if !discord_env::mirror_on(env) {
        return Some("MIRROR_APP_PROJECTS isn't 1 in the bot's env file".into());
    }
    None
}

/// The outcome that stands in for starting, when the bot's folder already says it runs (or runs
/// elsewhere). `None` when a start may go ahead.
pub fn outcome_for_status(status: &BotStatus) -> Option<Outcome> {
    match status {
        BotStatus::NotRunning => None,
        BotStatus::Running { pid } => Some(Outcome::AlreadyRunning { pid: *pid }),
        BotStatus::OtherSystem { os, .. } => Some(Outcome::OtherSystem { os: os.clone() }),
    }
}

/// The bot's program: the configured path, else the one beside this executable, else on PATH.
pub fn bot_program(settings: &Settings) -> Option<PathBuf> {
    let configured = settings.discord_bot_program.clone().or_else(|| std::env::var_os(BOT_PROGRAM_VAR).filter(|v| !v.is_empty()).map(PathBuf::from));
    pick_program(configured, sibling_program(), craft_anything_platform::which(BOT_NAME))
}

/// Pure form of [`bot_program`]: the first of the three that is given.
pub fn pick_program(configured: Option<PathBuf>, sibling: Option<PathBuf>, on_path: Option<PathBuf>) -> Option<PathBuf> {
    configured.or(sibling).or(on_path)
}

fn sibling_program() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let program = exe.parent()?.join(format!("{BOT_NAME}{}", std::env::consts::EXE_SUFFIX));
    program.is_file().then_some(program)
}

fn start(program: &Path, env_path: &Path, log: &Path) -> Outcome {
    let mut launch = Launch::new(program)
        .env(ENV_FILE_VAR, env_path)
        .label("Discord bot")
        .remediation("Run the bot by hand to see why it stopped, and check its log.")
        .hide_console()
        .log_to(log);
    if let Some(dir) = program.parent().filter(|d| d.is_dir()) {
        launch = launch.cwd(dir);
    }
    match launch.start_watched() {
        Err(e) => Outcome::Failed { why: e.message, log: Some(log.to_path_buf()) },
        Ok(launched) => {
            if launched.wait_timeout(START_CHECK).is_some() {
                return Outcome::Failed { why: "the bot stopped as it started; its log says why".into(), log: Some(log.to_path_buf()) };
            }
            Outcome::Started { pid: launched.pid(), log: log.to_path_buf() }
        }
    }
}

/// The bot as the UI shows it: set up or not, and whether it runs.
pub fn snapshot() -> Snapshot {
    let (_, env) = match read_bot_env() {
        Ok(Some(found)) => found,
        Ok(None) => return Snapshot::NotConfigured { why: "no Discord bot env file".into() },
        Err(why) => return Snapshot::Unknown { why },
    };
    match discord_env::register_dir(&env) {
        Ok(Some(_)) => {}
        Ok(None) => return Snapshot::NotConfigured { why: "MIRROR_APP_PROJECTS isn't 1 in the bot's env file".into() },
        Err(why) => return Snapshot::Unknown { why },
    }
    match discord_env::bot_dir(&env).and_then(|dir| discord_pid::status(&dir)) {
        Ok(status) => Snapshot::Known(status),
        Err(why) => Snapshot::Unknown { why },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs.iter().map(|(k, v)| ((*k).to_string(), (*v).to_string())).collect()
    }

    #[test]
    fn a_set_register_variable_wins_over_the_env_file() -> Result<(), String> {
        let e = env(&[("PORTS_ROOT", "/srv/ports"), ("MIRROR_APP_PROJECTS", "1")]);
        let got = resolve_register_dir(Some(OsStr::new("/given/register")), Some(&e))?;
        assert_eq!(got, Some(PathBuf::from("/given/register")));
        Ok(())
    }

    /// A `PORTS_ROOT` this system reads as it is (a Linux path on Windows needs a WSL distro).
    const PORTS: &str = if cfg!(windows) { "C:/srv/ports" } else { "/srv/ports" };

    #[test]
    fn an_empty_register_variable_counts_as_unset() -> Result<(), String> {
        let e = env(&[("PORTS_ROOT", PORTS), ("MIRROR_APP_PROJECTS", "1")]);
        assert_eq!(resolve_register_dir(Some(OsStr::new("")), Some(&e))?, discord_env::register_dir(&e)?);
        Ok(())
    }

    #[test]
    fn unset_variable_with_mirroring_on_derives_the_bot_register() -> Result<(), String> {
        let e = env(&[("PORTS_ROOT", PORTS), ("MIRROR_APP_PROJECTS", "1")]);
        let got = resolve_register_dir(None, Some(&e))?;
        assert_eq!(got, Some(PathBuf::from(PORTS).join(".bot").join("register")));
        assert!(got.is_some(), "the derived folder is named");
        Ok(())
    }

    #[test]
    fn mirroring_off_or_no_env_file_registers_nowhere() -> Result<(), String> {
        let off = env(&[("PORTS_ROOT", "/srv/ports"), ("MIRROR_APP_PROJECTS", "0")]);
        assert_eq!(resolve_register_dir(None, Some(&off))?, None);
        assert_eq!(resolve_register_dir(None, None)?, None);
        Ok(())
    }

    #[test]
    fn auto_start_is_on_by_default_when_mirroring_is_set_up() {
        let e = env(&[("MIRROR_APP_PROJECTS", "1")]);
        assert_eq!(not_started_because(&e, None), None);
        assert_eq!(not_started_because(&e, Some(true)), None);
    }

    #[test]
    fn auto_start_stays_off_when_the_setting_or_mirroring_says_so() {
        let on = env(&[("MIRROR_APP_PROJECTS", "1")]);
        assert!(not_started_because(&on, Some(false)).is_some_and(|why| why.contains("settings")));
        let off = env(&[("MIRROR_APP_PROJECTS", "0")]);
        assert!(not_started_because(&off, None).is_some_and(|why| why.contains("MIRROR_APP_PROJECTS")));
    }

    #[test]
    fn a_bot_that_already_runs_is_never_started_again() {
        assert_eq!(outcome_for_status(&BotStatus::Running { pid: Some(7) }), Some(Outcome::AlreadyRunning { pid: Some(7) }));
        assert_eq!(outcome_for_status(&BotStatus::NotRunning), None);
        assert!(matches!(outcome_for_status(&BotStatus::OtherSystem { os: "linux".into(), pid: 1 }), Some(Outcome::OtherSystem { .. })));
    }

    #[test]
    fn the_configured_program_beats_the_sibling_and_the_path() {
        let configured = Some(PathBuf::from("/opt/bot"));
        assert_eq!(pick_program(configured.clone(), Some(PathBuf::from("/app/bot")), Some(PathBuf::from("/usr/bin/bot"))), configured);
        assert_eq!(pick_program(None, Some(PathBuf::from("/app/bot")), Some(PathBuf::from("/usr/bin/bot"))), Some(PathBuf::from("/app/bot")));
        assert_eq!(pick_program(None, None, Some(PathBuf::from("/usr/bin/bot"))), Some(PathBuf::from("/usr/bin/bot")));
        assert_eq!(pick_program(None, None, None), None);
    }
}
