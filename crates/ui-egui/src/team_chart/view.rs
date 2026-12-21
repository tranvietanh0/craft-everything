//! What each card says: the builder's, a role's and the helpers'. Built from the team's agent data;
//! painting is in `card`. Engine behaviour is unchanged: this only words and sorts what it reports.

use crate::i18n::{tr, trf};
use crate::team_chart::Card;
use crate::theme::Tokens;
use craft_anything_ai::team::agent_files::FileOwner;
use craft_anything_ai::team::{AgentNode, AgentState, Team};
use craft_anything_engine::team::Role;
use egui::Color32;
use std::collections::BTreeMap;

/// The icons a role card may show. A role takes the one its id hashes to, so the icon stays put
/// when the team is reordered.
const ROLE_ICONS: [&str; 8] = ["search", "package", "file-code", "hammer", "flask-conical", "shield-check", "layers", "sparkles"];

/// Where a card stands. The pill shows its words and icon; colour only adds to them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    NotStarted,
    Working,
    Waiting,
    Quiet,
    Done,
    Failed,
    Stopped,
}

impl Status {
    pub fn label(self) -> String {
        tr(match self {
            Status::NotStarted => "Not started",
            Status::Working => "Working",
            Status::Waiting => "Waiting for you",
            Status::Quiet => "No activity",
            Status::Done => "Done",
            Status::Failed => "Failed",
            Status::Stopped => "Stopped",
        })
    }

    pub fn icon(self) -> &'static str {
        match self {
            Status::NotStarted => "minus",
            Status::Working => "loader",
            Status::Waiting => "moon",
            Status::Quiet => "circle-help",
            Status::Done => "check",
            Status::Failed => "triangle-alert",
            Status::Stopped => "circle-stop",
        }
    }

    pub fn colour(self, t: &Tokens) -> Color32 {
        match self {
            Status::NotStarted => t.text_faint,
            Status::Working => t.accent,
            Status::Waiting | Status::Quiet => t.warning,
            Status::Done => t.success,
            Status::Failed => t.danger,
            Status::Stopped => t.text_dim,
        }
    }

    pub(super) fn of(state: &AgentState) -> Status {
        match state {
            AgentState::Running | AgentState::InTool(_) => Status::Working,
            AgentState::Idle => Status::Waiting,
            AgentState::Quiet => Status::Quiet,
            AgentState::Done => Status::Done,
            AgentState::Failed => Status::Failed,
            AgentState::Stopped => Status::Stopped,
        }
    }
}

/// What one card shows.
pub struct CardView {
    pub card: Card,
    pub title: String,
    /// Under the title, in the code font: a role's id.
    pub tag: String,
    /// The icon in the card's corner.
    pub icon: &'static str,
    pub status: Status,
    /// What it is doing now (its latest tool call); empty when nothing is.
    pub now: String,
    /// Up to two more short lines: the counts, and what the subagent file says.
    pub detail: Vec<String>,
    /// Someone is working as this card now.
    pub live: bool,
}

/// The builder's card, from the conversation shown (none: not started).
pub fn builder_card(team: Option<&Team>) -> CardView {
    let Some(team) = team else {
        return CardView {
            card: Card::Builder,
            title: tr("Builder (Claude Code)"),
            tag: String::new(),
            icon: "bot",
            status: Status::NotStarted,
            now: String::new(),
            detail: vec![tr("The roles appear here as the build hands them work.")],
            live: false,
        };
    };
    let b = &team.builder;
    let mut detail = vec![trf("{n} agent(s), {live} working", &[("n", &b.count().to_string()), ("live", &b.live().to_string())])];
    detail.extend(counts_line(std::slice::from_ref(b)));
    CardView {
        card: Card::Builder,
        title: tr("Builder (Claude Code)"),
        tag: String::new(),
        icon: "bot",
        status: Status::of(&b.state),
        now: now_line(std::slice::from_ref(b)),
        detail,
        live: b.state.is_live(),
    }
}

/// A role's card: lit while a subagent works as it; otherwise where its subagent file stands.
pub fn role_card(role: &Role, nodes: &[AgentNode], file: &str) -> CardView {
    let detail = if nodes.is_empty() { vec![file.to_string()] } else { counts_line(nodes).into_iter().collect() };
    CardView {
        card: Card::Role(role.id.clone()),
        title: role.name.clone(),
        tag: role.id.clone(),
        icon: role_icon(&role.id),
        status: group_status(nodes),
        now: now_line(nodes),
        detail,
        live: nodes.iter().any(|n| n.state.is_live()),
    }
}

/// The card for subagents that aren't a role.
pub fn others_card(others: &[AgentNode]) -> CardView {
    let live = others.iter().filter(|n| n.state.is_live()).count();
    let mut kinds: Vec<&str> = others.iter().map(|n| n.kind.as_str()).collect();
    kinds.sort_unstable();
    kinds.dedup();
    CardView {
        card: Card::Others,
        title: tr("Other helpers"),
        tag: String::new(),
        icon: "wrench",
        status: group_status(others),
        now: now_line(others),
        detail: vec![trf("{n} subagent(s), {live} working", &[("n", &others.len().to_string()), ("live", &live.to_string())]), kinds.join(", ")],
        live: live > 0,
    }
}

/// Where a role's subagent file stands, in words.
pub fn file_line(clean_room: bool, files: &Result<BTreeMap<String, FileOwner>, String>, id: &str) -> String {
    if clean_room {
        return tr("Not written in Clean room");
    }
    match files {
        Err(e) => trf("Can't read .claude/agents: {e}", &[("e", e)]),
        Ok(files) => match files.get(id) {
            Some(FileOwner::Craft) => tr("Subagent file written"),
            Some(FileOwner::Person) => tr("Your own subagent file is used"),
            None => tr("Written at the next Deep build"),
        },
    }
}

/// The icon for a role: stable for its id, from the list above.
pub fn role_icon(id: &str) -> &'static str {
    let hash = id.bytes().fold(0usize, |h, b| h.wrapping_mul(31).wrapping_add(usize::from(b)));
    ROLE_ICONS[hash % ROLE_ICONS.len()]
}

/// A group's status: working if any of its agents is, else the latest one's state.
fn group_status(nodes: &[AgentNode]) -> Status {
    if nodes.iter().any(|n| n.state.is_live()) {
        return Status::Working;
    }
    nodes.last().map_or(Status::NotStarted, |n| Status::of(&n.state))
}

/// What the newest working agent is doing: its latest tool call, else the tool it is in.
fn now_line(nodes: &[AgentNode]) -> String {
    let Some(node) = nodes.iter().rev().find(|n| n.state.is_live()) else {
        return String::new();
    };
    let tool = match &node.state {
        AgentState::InTool(tool) => Some(tool.as_str()),
        _ => None,
    };
    let what = node.recent.last().map(String::as_str).or(tool).unwrap_or_default();
    if what.is_empty() {
        return tr("Working on it");
    }
    trf("Now: {what}", &[("what", what)])
}

/// Tool calls, tokens and how many times it started, summed over the agents in the group.
fn counts_line(nodes: &[AgentNode]) -> Option<String> {
    let mut parts = Vec::new();
    let calls: Vec<u64> = nodes.iter().filter_map(|n| n.tool_uses).collect();
    if !calls.is_empty() {
        parts.push(trf("{n} tool call(s)", &[("n", &calls.iter().sum::<u64>().to_string())]));
    }
    let tokens: Vec<u64> = nodes.iter().filter_map(|n| n.tokens).collect();
    if !tokens.is_empty() {
        parts.push(trf("{n} tokens", &[("n", &tokens.iter().sum::<u64>().to_string())]));
    }
    if nodes.len() > 1 {
        parts.push(trf("Started {n} times in this conversation", &[("n", &nodes.len().to_string())]));
    }
    (!parts.is_empty()).then(|| parts.join(" · "))
}
