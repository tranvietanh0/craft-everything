//! One event → one line for the batched "Log" thread. The board shows the summary; this keeps the detail.

use crate::events::Event;
use craft_anything_i18n::{tr, trf};

/// `None` for events that stay off the Log thread (the board or a stored turn already shows them).
pub fn log_line(event: &Event) -> Option<String> {
    match event {
        Event::AgentText { text } => Some(text.clone()),
        Event::Status { text } => Some(format!("· {text}")),
        Event::Step { label, text, .. } => Some(format!("## {label}: {text}")),
        Event::Output { text } => Some(format!("stderr: {text}")),
        Event::ToolStarted { tool, .. } => Some(format!("▶ {tool}")),
        Event::ToolFinished { tool, ok, summary, .. } => {
            let mark = if *ok { "✔" } else { "✖" };
            Some(format!("{mark} {tool}: {summary}"))
        }
        Event::ConsentNeeded { tool, title, .. } => {
            Some(trf("approval wanted for {tool} ({title}); refused under --unattended", &[("tool", tool), ("title", title)]))
        }
        Event::Ask { title, .. } => Some(trf("question: {title}", &[("title", title)])),
        Event::Checked { check, passed, .. } => {
            let verdict = if *passed { "check {check}: passed" } else { "check {check}: failed" };
            Some(trf(verdict, &[("check", check)]))
        }
        Event::Error { message, .. } => Some(trf("error: {message}", &[("message", message)])),
        Event::Preview { url } => Some(trf("preview: {url}", &[("url", url)])),
        Event::Project { .. } | Event::TurnDone { .. } | Event::Note {} | Event::Feature { .. } | Event::Finished { .. } | Event::Other => None,
    }
}

/// A notice for the port's channel itself (not the Log thread) when the run needs the person:
/// Claude Code waits at a dialog in herdr, or asks to trust the project folder. `None` otherwise.
/// It says where to answer; there is no button here, so no one in the server can approve
/// something that runs on the computer that builds.
pub fn notice(event: &Event) -> Option<String> {
    use craft_anything_ai::cli_agents::herdr::{WAITING_STATUS, trust};
    match event {
        Event::Error { message, .. } => trust::asked_folder(message).map(|folder| {
            // The button is named as the desktop app shows it, in whichever language that is.
            let button = tr("Trust this folder and continue");
            trf(
                "🔐 Claude Code is asking to trust `{folder}`. Press **{button}** in the desktop app, and the build carries on.",
                &[("folder", folder), ("button", &button)],
            )
        }),
        Event::Status { text } if text.starts_with(WAITING_STATUS) => {
            Some(trf("⏸ {text}\nAnswer it in the desktop app or in that herdr pane; the build waits until then.", &[("text", text)]))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::{Line, parse_line};

    fn line_for(json: &str) -> Option<String> {
        match parse_line(json) {
            Ok(Some(Line::Event(e))) => log_line(&e),
            _ => None,
        }
    }

    #[test]
    fn agent_text_is_logged_verbatim() {
        assert_eq!(line_for(r#"{"type":"agent_text","text":"Built it."}"#).as_deref(), Some("Built it."));
    }

    #[test]
    fn board_only_events_stay_off_the_log() {
        assert_eq!(
            line_for(r#"{"type":"turn_done","backend":"x","input_tokens":1,"output_tokens":1,"tokens_unknown":false,"cost_usd":null,"cost_is_estimate":true}"#),
            None
        );
        assert_eq!(line_for(r#"{"type":"finished","ok":true,"message":"done"}"#), None);
    }

    #[test]
    fn a_refused_approval_says_it_was_refused() {
        let line = line_for(r#"{"type":"consent_needed","call_id":"c1","tool":"install","title":"Install SDK","explanation":"needs approval"}"#);
        assert!(line.is_some_and(|l| l.contains("refused")));
    }

    #[test]
    fn a_wait_or_a_trust_question_gets_a_channel_notice_and_nothing_else_does() {
        use craft_anything_ai::cli_agents::herdr::{WAITING_STATUS, trust};
        let wait = Event::Status { text: format!("{WAITING_STATUS}: it is asking you.") };
        assert!(notice(&wait).is_some_and(|n| n.contains("desktop app")));
        let ask = format!("{}C:/ports/app{}\"craft app\").", trust::ASKS_PREFIX, trust::ASKS_SUFFIX);
        let asked = Event::Error { message: ask, remediation: None, log: None };
        assert!(notice(&asked).is_some_and(|n| n.contains("C:/ports/app") && n.contains("Trust this folder")));
        assert_eq!(notice(&Event::Status { text: "Building".into() }), None);
        assert_eq!(notice(&Event::Error { message: "boom".into(), remediation: None, log: None }), None);
    }
}
