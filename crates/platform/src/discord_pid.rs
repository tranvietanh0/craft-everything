//! Whether the Discord porter bot is running, for the desktop app that starts it and the bot that
//! refuses a second copy. The bot holds an exclusive lock on `<PORTS_ROOT>/.bot/bot.lock` for its
//! whole life, so two bots can never both run and a crashed bot's lock is released by the system.
//! `bot.pid` beside it records the process id and the system it runs on, for display, and for a
//! bot on another system (WSL under Windows) that the lock can't be checked across.

use serde::{Deserialize, Serialize};
use std::fs::{File, OpenOptions, TryLockError};
use std::path::{Path, PathBuf};

pub const LOCK_FILE: &str = "bot.lock";
pub const PID_FILE: &str = "bot.pid";

/// What the bot's folder says about a bot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BotStatus {
    NotRunning,
    /// Running on this system; the pid is `None` when the lock is held but the pid file isn't read.
    Running {
        pid: Option<u32>,
    },
    /// Running on another system (`os` is that system's name), which this one can't check.
    OtherSystem {
        os: String,
        pid: u32,
    },
}

/// The pid file's contents.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Record {
    pid: u32,
    os: String,
    started_ms: u64,
}

/// The result of a bot trying to take its folder.
#[derive(Debug)]
pub enum Claimed {
    /// This process is the bot: it holds the lock until the claim is dropped.
    Held(Claim),
    AlreadyRunning {
        pid: Option<u32>,
    },
}

/// The bot's hold on its folder. Dropping it removes `bot.pid` (when it still names this process)
/// and releases the lock.
#[derive(Debug)]
pub struct Claim {
    _lock: File,
    pid_path: PathBuf,
    pid: u32,
}

impl Drop for Claim {
    fn drop(&mut self) {
        if read_record(&self.pid_path).ok().flatten().is_some_and(|r| r.pid == self.pid)
            && let Err(e) = std::fs::remove_file(&self.pid_path)
        {
            log::warn!("couldn't remove {}: {e}", self.pid_path.display());
        }
    }
}

/// Whether a bot runs against `bot_dir` (`PORTS_ROOT/.bot`).
pub fn status(bot_dir: &Path) -> Result<BotStatus, String> {
    let record = read_record(&bot_dir.join(PID_FILE))?;
    if let Some(r) = record.as_ref().filter(|r| r.os != std::env::consts::OS) {
        return Ok(BotStatus::OtherSystem { os: r.os.clone(), pid: r.pid });
    }
    let lock_path = bot_dir.join(LOCK_FILE);
    let file = match OpenOptions::new().read(true).open(&lock_path) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(BotStatus::NotRunning),
        Err(e) => return Err(format!("couldn't open {}: {e}", lock_path.display())),
    };
    match file.try_lock() {
        // Dropping the file releases the lock it just took.
        Ok(()) => Ok(BotStatus::NotRunning),
        Err(TryLockError::WouldBlock) => Ok(BotStatus::Running { pid: record.map(|r| r.pid) }),
        Err(TryLockError::Error(e)) => Err(format!("couldn't check {}: {e}", lock_path.display())),
    }
}

/// Takes the bot's folder for this process, or says another bot holds it. `started_ms` is the
/// start time written to the pid file.
pub fn claim(bot_dir: &Path, started_ms: u64) -> Result<Claimed, String> {
    std::fs::create_dir_all(bot_dir).map_err(|e| format!("couldn't create {}: {e}", bot_dir.display()))?;
    let lock_path = bot_dir.join(LOCK_FILE);
    let lock = OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .open(&lock_path)
        .map_err(|e| format!("couldn't open {}: {e}", lock_path.display()))?;
    match lock.try_lock() {
        Ok(()) => {}
        Err(TryLockError::WouldBlock) => {
            let pid = read_record(&bot_dir.join(PID_FILE)).ok().flatten().map(|r| r.pid);
            return Ok(Claimed::AlreadyRunning { pid });
        }
        Err(TryLockError::Error(e)) => return Err(format!("couldn't lock {}: {e}", lock_path.display())),
    }
    let pid = std::process::id();
    let record = Record { pid, os: std::env::consts::OS.to_string(), started_ms };
    let bytes = serde_json::to_vec_pretty(&record).map_err(|e| e.to_string())?;
    let pid_path = bot_dir.join(PID_FILE);
    crate::fs::write_atomic(&pid_path, &bytes).map_err(|e| e.message)?;
    Ok(Claimed::Held(Claim { _lock: lock, pid_path, pid }))
}

/// The pid file, `None` when there is none. A file that can't be read or parsed is an error: the
/// bot is not guessed at.
fn read_record(path: &Path) -> Result<Option<Record>, String> {
    match std::fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes).map(Some).map_err(|e| format!("{} isn't valid: {e}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("couldn't read {}: {e}", path.display())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn held(dir: &Path) -> Result<Claim, String> {
        match claim(dir, 1)? {
            Claimed::Held(c) => Ok(c),
            Claimed::AlreadyRunning { pid } => Err(format!("unexpectedly running ({pid:?})")),
        }
    }

    #[test]
    fn a_folder_with_no_bot_is_not_running() -> Result<(), String> {
        let d = tempfile::tempdir().map_err(|e| e.to_string())?;
        assert_eq!(status(&d.path().join(".bot"))?, BotStatus::NotRunning);
        Ok(())
    }

    #[test]
    fn a_second_claim_is_refused_while_the_first_holds_the_folder() -> Result<(), String> {
        let d = tempfile::tempdir().map_err(|e| e.to_string())?;
        let bot = d.path().join(".bot");
        let first = held(&bot)?;
        assert_eq!(status(&bot)?, BotStatus::Running { pid: Some(std::process::id()) });
        assert!(matches!(claim(&bot, 2)?, Claimed::AlreadyRunning { .. }));
        drop(first);
        assert_eq!(status(&bot)?, BotStatus::NotRunning);
        Ok(())
    }

    #[test]
    fn dropping_the_claim_removes_its_pid_file() -> Result<(), String> {
        let d = tempfile::tempdir().map_err(|e| e.to_string())?;
        let bot = d.path().join(".bot");
        drop(held(&bot)?);
        assert!(!bot.join(PID_FILE).exists());
        Ok(())
    }

    #[test]
    fn a_bot_on_another_system_is_reported_not_checked() -> Result<(), String> {
        let d = tempfile::tempdir().map_err(|e| e.to_string())?;
        let other = if std::env::consts::OS == "windows" { "linux" } else { "windows" };
        let record = Record { pid: 4242, os: other.to_string(), started_ms: 1 };
        std::fs::write(d.path().join(PID_FILE), serde_json::to_vec(&record).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        assert_eq!(status(d.path())?, BotStatus::OtherSystem { os: other.to_string(), pid: 4242 });
        Ok(())
    }

    #[test]
    fn a_pid_file_that_is_not_valid_is_an_error_not_a_guess() -> Result<(), String> {
        let d = tempfile::tempdir().map_err(|e| e.to_string())?;
        std::fs::write(d.path().join(PID_FILE), b"not json").map_err(|e| e.to_string())?;
        assert!(status(d.path()).is_err());
        Ok(())
    }
}
