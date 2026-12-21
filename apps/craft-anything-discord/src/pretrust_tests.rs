use super::*;
use craft_anything_ai::cli_agents::herdr::trust::{TRUST_KEY, trust_key};
use serde_json::{Value, json};
use std::fs;

/// `PORTS_ROOT` with one port the bot made (`<root>/app/bot.json`).
fn ports() -> (tempfile::TempDir, PathBuf) {
    let root = tempfile::tempdir().unwrap();
    let port = root.path().join("app");
    fs::create_dir(&port).unwrap();
    fs::write(PortState::path(&port), b"{}").unwrap();
    (root, port)
}

fn config_with(value: &Value) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(".claude.json");
    fs::write(&path, format!("{}\n", serde_json::to_string_pretty(value).unwrap())).unwrap();
    (dir, path)
}

fn sample() -> Value {
    json!({
        "numStartups": 42,
        "projects": {
            "C:/Projects/other": {"allowedTools": ["Bash"], "hasTrustDialogAccepted": false, "lastCost": 0.25}
        },
        "theme": "dark"
    })
}

#[test]
fn a_port_folder_inside_ports_root_gives_its_project_folder() {
    let (root, port) = ports();
    let project = port_project(root.path(), &port).expect("inside PORTS_ROOT");
    assert_eq!(project, fs::canonicalize(&port).unwrap().join("project"));
    assert!(project.is_dir(), "the project folder is made when missing");
}

#[test]
fn a_folder_outside_ports_root_is_refused() {
    let (root, _) = ports();
    let elsewhere = tempfile::tempdir().unwrap();
    fs::write(PortState::path(elsewhere.path()), b"{}").unwrap();
    assert!(matches!(port_project(root.path(), elsewhere.path()), Err(TrustError::Outside { .. })));
    assert!(!elsewhere.path().join("project").exists(), "nothing is made outside");
}

#[test]
fn ports_root_itself_and_deeper_folders_are_refused() {
    let (root, port) = ports();
    fs::write(PortState::path(root.path()), b"{}").unwrap();
    assert!(matches!(port_project(root.path(), root.path()), Err(TrustError::Outside { .. })), "PORTS_ROOT itself");
    let deeper = port.join("input");
    fs::create_dir(&deeper).unwrap();
    fs::write(PortState::path(&deeper), b"{}").unwrap();
    assert!(matches!(port_project(root.path(), &deeper), Err(TrustError::Outside { .. })), "only PORTS_ROOT/<slug>");
}

#[test]
fn a_path_with_dot_dot_is_refused_before_it_is_resolved() {
    let (root, _) = ports();
    let sneaky = root.path().join("app").join("..").join("app");
    assert!(matches!(port_project(root.path(), &sneaky), Err(TrustError::ParentDir(_))));
    let escaping = root.path().join("..").join("somewhere");
    assert!(matches!(port_project(root.path(), &escaping), Err(TrustError::ParentDir(_))));
}

#[test]
fn a_port_without_bot_json_is_not_ours() {
    let root = tempfile::tempdir().unwrap();
    let port = root.path().join("hand-made");
    fs::create_dir(&port).unwrap();
    assert!(matches!(port_project(root.path(), &port), Err(TrustError::NotOurPort(_))));
}

#[cfg(unix)]
#[test]
fn a_link_out_of_ports_root_is_refused() {
    let (root, port) = ports();
    let outside = tempfile::tempdir().unwrap();
    // The project folder is a link to a folder elsewhere.
    std::os::unix::fs::symlink(outside.path(), port.join("project")).unwrap();
    assert!(matches!(port_project(root.path(), &port), Err(TrustError::Outside { .. })));
    // The port folder itself is a link to a folder elsewhere that has a bot.json.
    fs::write(PortState::path(outside.path()), b"{}").unwrap();
    let linked = root.path().join("linked");
    std::os::unix::fs::symlink(outside.path(), &linked).unwrap();
    assert!(matches!(port_project(root.path(), &linked), Err(TrustError::Outside { .. })));
}

#[test]
fn with_the_flag_off_or_another_backend_nothing_is_touched() {
    let (root, port) = ports();
    let (_dir, path) = config_with(&sample());
    let before = fs::read(&path).unwrap();
    for (enabled, backend) in [(false, Some(herdr::DISPLAY)), (true, Some("Claude Code")), (true, None)] {
        let done = maybe_pretrust(enabled, backend, root.path(), &port, Some(&path), &Host::Native);
        assert_eq!(done, Ok(None), "{enabled} {backend:?}");
    }
    assert_eq!(fs::read(&path).unwrap(), before);
    assert!(!port.join("project").exists(), "not even the project folder is made");
}

#[test]
fn with_the_flag_on_the_ports_project_folder_is_trusted() {
    let (root, port) = ports();
    let (_dir, path) = config_with(&sample());
    let done = maybe_pretrust(true, Some(" claude code (herdr) "), root.path(), &port, Some(&path), &Host::Native).expect("trusted");
    let (key, granted) = done.expect("the flag is on");
    assert_eq!(granted, trust::Granted::Added);
    assert_eq!(key, trust_key(&Host::Native, &fs::canonicalize(&port).unwrap().join("project")));
    let after: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(after["projects"][key.as_str()][TRUST_KEY], json!(true));
}

#[test]
fn only_the_herdr_backend_counts() {
    assert!(uses_herdr(Some(herdr::DISPLAY)) && uses_herdr(Some(herdr::ID)));
    assert!(!uses_herdr(Some("Claude Code")) && !uses_herdr(None) && !uses_herdr(Some("")));
}
