//! Whether the desktop app starts the Discord porter bot itself (`discord_bot_autostart_set`), and
//! what the bot's state is (docs/discord-bot.md, "Starting the bot from the app"). Turning it on
//! starts the bot now when it is set up and not running; the answer says what happened.

use craft_anything_engine::discord_autostart::{self, BOT_LOG_FILE, Outcome, Snapshot};
use craft_anything_engine::tool::{Ctx, Effects, Requires, ToolOutput, ToolSpec, Toolset, parse_params, schema_of};
use craft_anything_evidence::ToolError;
use craft_anything_platform::discord_pid::BotStatus;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};

pub fn specs() -> Vec<ToolSpec> {
    vec![ToolSpec {
        id: "discord_bot_autostart_set",
        title: "Start the Discord bot automatically",
        summary: "Turn the app's automatic start of the Discord porter bot on or off. On (the default) starts the bot when a project is made or the app opens, when the bot's env file turns mirroring on (MIRROR_APP_PROJECTS=1) and the bot isn't already running; it never starts a second one. Off stops the app starting it; a bot already running is left alone. The answer names the bot's state (not configured, running, running on another system, or not running) and what the start attempt did. Saved to the settings before anything starts.",
        beginner: "Lets the app start the Discord bot for you, or stops it doing that.",
        toolset: Toolset::Setup,
        effects: Effects::WRITES_FILESYSTEM.union(Effects::MUTATES_SESSION).union(Effects::LAUNCHES_PROCESS),
        requires: Requires::Nothing,
        input_schema: schema_of::<AutostartParams>,
        run: set_autostart,
    }]
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct AutostartParams {
    /// `true` lets the app start the Discord bot; `false` stops it doing so.
    enabled: bool,
}

fn set_autostart(ctx: &mut Ctx<'_>, params: Value) -> Result<ToolOutput, ToolError> {
    let p: AutostartParams = parse_params(params)?;
    let mut next = ctx.session.settings.clone();
    next.discord_autostart = Some(p.enabled);
    let path = ctx.session.config_dir().join("config.toml");
    next.save_to(&path)?;
    ctx.session.settings = next;
    let started = if p.enabled {
        let outcome = discord_autostart::ensure(&ctx.session.settings, &ctx.session.config_dir().join(BOT_LOG_FILE));
        outcome_json(&outcome)
    } else {
        json!({"status": "left alone"})
    };
    Ok(ToolOutput::Value(json!({
        "autostart": p.enabled,
        "bot": snapshot_json(&discord_autostart::snapshot()),
        "start": started,
        "path": path.display().to_string(),
    })))
}

/// The bot's state as the answer reports it.
pub fn snapshot_json(snapshot: &Snapshot) -> Value {
    match snapshot {
        Snapshot::NotConfigured { why } => json!({"state": "not_configured", "why": why}),
        Snapshot::Unknown { why } => json!({"state": "unknown", "why": why}),
        Snapshot::Known(BotStatus::NotRunning) => json!({"state": "not_running"}),
        Snapshot::Known(BotStatus::Running { pid }) => json!({"state": "running", "pid": pid}),
        Snapshot::Known(BotStatus::OtherSystem { os, pid }) => json!({"state": "running_elsewhere", "os": os, "pid": pid}),
    }
}

/// What a start attempt did, as the answer reports it.
pub fn outcome_json(outcome: &Outcome) -> Value {
    match outcome {
        Outcome::NotStarted { why } => json!({"status": "not_started", "why": why}),
        Outcome::AlreadyRunning { pid } => json!({"status": "already_running", "pid": pid}),
        Outcome::OtherSystem { os } => json!({"status": "running_elsewhere", "os": os}),
        Outcome::Started { pid, log } => json!({"status": "started", "pid": pid, "log": log.display().to_string()}),
        Outcome::Failed { why, log } => json!({"status": "failed", "why": why, "log": log.as_ref().map(|l| l.display().to_string())}),
    }
}
