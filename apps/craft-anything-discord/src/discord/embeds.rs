//! Embeds: the pinned app profile and the progress board (tester cards are drawn in `card`).

use chrono::{DateTime, Utc};
use craft_anything_discord::board::BoardView;
use craft_anything_discord::identify::AppIdentity;
use craft_anything_discord::run::Target;
use craft_anything_discord::state::PortState;
use craft_anything_discord::text::clip;
use craft_anything_i18n::{tr, trf};
use serenity::all::{Colour, CreateEmbed, UserId};

/// Discord's limit for one embed field's value, in characters.
const FIELD_LIMIT: usize = 1_024;
/// Discord's limit for an embed description, in characters.
const DESCRIPTION_LIMIT: usize = 4_096;
const BYTES_PER_MB: f64 = 1024.0 * 1024.0;
const RUNNING: Colour = Colour::BLURPLE;
const PASSED: Colour = Colour::DARK_GREEN;
const FAILED: Colour = Colour::RED;
/// A tester card.
pub const TESTING: Colour = Colour::GOLD;

pub fn profile_embed(app: &AppIdentity, target: Target, requester: UserId, file_name: &str, bytes: u64) -> CreateEmbed {
    let name = if app.label_from_file { format!("{} (name from file)", app.label) } else { app.label.clone() };
    // Display only: the size in MB with one decimal.
    let size = format!("{:.1} MB", bytes as f64 / BYTES_PER_MB);
    CreateEmbed::new()
        .title(clip(&trf("App profile: {name}", &[("name", &name)]), 256))
        .colour(RUNNING)
        .field(tr("Name"), clip(&name, FIELD_LIMIT), true)
        .field(tr("Package"), clip(app.package.as_deref().unwrap_or(&tr("unknown")), FIELD_LIMIT), true)
        .field(tr("Target"), target.label(), true)
        .field(tr("Requested by"), format!("<@{requester}>"), true)
        .field(tr("File"), clip(&format!("{file_name} ({size})"), FIELD_LIMIT), true)
}

/// The board of a port as its state has it at `now`: the last job's running time and usage. `None`
/// before the port has a board.
pub fn port_board(state: &PortState, now: DateTime<Utc>) -> Option<CreateEmbed> {
    let board = state.board.as_ref()?;
    let elapsed = state.last_job().map(|j| j.elapsed(now)).unwrap_or_default();
    Some(board_embed(&state.label, &board.render(elapsed, state.usage_line(None))))
}

pub fn board_embed(label: &str, view: &BoardView) -> CreateEmbed {
    let steps: Vec<String> = view.steps.iter().map(|s| format!("{} {}", s.marker, s.label)).collect();
    let description = clip(&format!("{}\n\n{}", steps.join("  ·  "), view.activity), DESCRIPTION_LIMIT);
    let colour = match view.outcome.as_deref() {
        None => RUNNING,
        Some(o) if o.starts_with('✅') => PASSED,
        Some(_) => FAILED,
    };
    let mut embed = CreateEmbed::new()
        .title(clip(&trf("Progress: {label}", &[("label", label)]), 256))
        .description(description)
        .colour(colour)
        .field(tr("Elapsed"), view.elapsed.clone(), true)
        .field(tr("Usage"), clip(&view.usage, FIELD_LIMIT), true);
    if let Some(check) = &view.last_check {
        embed = embed.field(tr("Last check"), clip(check, FIELD_LIMIT), false);
    }
    if !view.features.is_empty() {
        embed = embed.field(tr("Features"), clip(&view.features.join("\n"), FIELD_LIMIT), false);
    }
    if let Some(preview) = &view.preview {
        embed = embed.field(tr("Preview"), clip(preview, FIELD_LIMIT), false);
    }
    if let Some(outcome) = &view.outcome {
        embed = embed.field(tr("Result"), clip(outcome, FIELD_LIMIT), false);
    }
    embed
}
