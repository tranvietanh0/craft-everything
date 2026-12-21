use super::*;
use craft_anything_engine::workspace::{TargetRef, Workspace};
use craft_anything_engine::{CallOptions, Caller, Consent, Engine};
use serde_json::json;
use std::fs;

fn config_with(value: &Value) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(".claude.json");
    fs::write(&path, format!("{}\n", serde_json::to_string_pretty(value).unwrap())).unwrap();
    (dir, path)
}

fn sample() -> Value {
    json!({
        "numStartups": 42,
        "oauthAccount": {"emailAddress": "someone@example.com", "nested": [1, 2.5, null, "x"]},
        "projects": {
            "C:/Projects/other": {"allowedTools": ["Bash"], "hasTrustDialogAccepted": false, "lastCost": 0.25},
            "C:/Projects/ports/app/project": {"allowedTools": [], "lastSessionId": "abc", "hasTrustDialogAccepted": false}
        },
        "theme": "dark"
    })
}

#[test]
fn only_that_folders_trust_changes_and_every_other_value_stays() {
    let (_dir, path) = config_with(&sample());
    assert_eq!(grant(&path, "C:/Projects/ports/app/project"), Ok(Granted::Added));
    let after: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    let mut expected = sample();
    expected["projects"]["C:/Projects/ports/app/project"]["hasTrustDialogAccepted"] = json!(true);
    assert_eq!(after, expected);
    assert!(fs::read(&path).unwrap().ends_with(b"}\n"), "the final newline is kept");
}

#[test]
fn a_folder_with_no_entry_gets_one_with_only_the_trust_key() {
    let (_dir, path) = config_with(&json!({"theme": "dark"}));
    assert_eq!(grant(&path, "C:/Projects/ports/new/project"), Ok(Granted::Added));
    let after: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(after, json!({"theme": "dark", "projects": {"C:/Projects/ports/new/project": {"hasTrustDialogAccepted": true}}}));
}

#[test]
fn an_already_trusted_folder_leaves_the_file_unwritten() {
    let mut value = sample();
    value["projects"]["C:/Projects/ports/app/project"]["hasTrustDialogAccepted"] = json!(true);
    let (_dir, path) = config_with(&value);
    let before = fs::read(&path).unwrap();
    assert_eq!(grant(&path, "C:/Projects/ports/app/project"), Ok(Granted::AlreadyTrusted));
    assert_eq!(fs::read(&path).unwrap(), before);
}

#[test]
fn an_unparseable_or_oddly_shaped_config_is_refused_and_left_alone() {
    for (text, unparseable) in [("{\"projects\": {", true), ("[1, 2]", false), ("{\"projects\": 3}", false)] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(".claude.json");
        fs::write(&path, text).unwrap();
        let err = grant(&path, "C:/x").unwrap_err();
        let expected = if unparseable { matches!(err, TrustError::ConfigUnparseable { .. }) } else { matches!(err, TrustError::ConfigShape { .. }) };
        assert!(expected, "{text}: {err:?}");
        assert_eq!(fs::read_to_string(&path).unwrap(), text, "{text}");
    }
}

#[test]
fn a_missing_config_is_never_created() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(".claude.json");
    assert!(matches!(grant(&path, "C:/x"), Err(TrustError::ConfigMissing(_))));
    assert!(!path.exists());
}

#[test]
fn the_write_leaves_no_temporary_file_behind() {
    let (dir, path) = config_with(&sample());
    assert_eq!(grant(&path, "C:/Projects/ports/app/project"), Ok(Granted::Added));
    let names: Vec<String> = fs::read_dir(dir.path()).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    assert_eq!(names, vec![".claude.json".to_owned()]);
}

#[test]
fn the_key_is_the_folder_as_windows_claude_code_writes_it() {
    let wsl = Host::Wsl { distro: "Ubuntu-24.04".to_owned() };
    assert_eq!(trust_key(&wsl, Path::new("/mnt/c/Projects/ports/app/project")), "C:/Projects/ports/app/project");
    assert_eq!(trust_key(&wsl, Path::new("/home/me/ports/app/project")), "//wsl.localhost/Ubuntu-24.04/home/me/ports/app/project");
    assert_eq!(config_path(Some(Path::new("C:\\Users\\me\\.claude.json")), &wsl), Ok(PathBuf::from("/mnt/c/Users/me/.claude.json")));
}

#[test]
fn trust_folder_records_the_key_it_returns_in_the_given_config() {
    let folder = tempfile::tempdir().unwrap();
    let (_dir, path) = config_with(&sample());
    let (key, granted) = trust_folder(folder.path(), Some(&path), &Host::Native).expect("trusted");
    assert_eq!(granted, Granted::Added);
    assert_eq!(key, trust_key(&Host::Native, folder.path()));
    let after: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(after["projects"][key.as_str()][TRUST_KEY], json!(true));
    assert_eq!(after["theme"], json!("dark"), "the rest of the config keeps its values");
}

#[test]
fn only_the_project_and_folders_inside_it_count() {
    let project = Path::new("C:/work/game-port");
    assert!(inside(project, project));
    assert!(inside(project, Path::new("C:/work/game-port/investigation.cany")));
    assert!(inside(project, Path::new("C:/work/game-port/")));
    assert!(!inside(project, Path::new("C:/work/game-port2")), "a sibling sharing the prefix is outside");
    assert!(!inside(project, Path::new("C:/work")));
    assert!(!inside(project, Path::new("C:/work/game-port/../other")), "`..` never counts as inside");
}

fn call(e: &Engine, params: Value) -> Result<craft_anything_engine::ToolOutput, ToolError> {
    e.call("project_folder_trust", params, CallOptions::new(Caller::Cli).with_consent(Consent::Granted))
}

#[test]
fn the_tool_needs_a_project() {
    let e = Engine::shared(craft_anything_engine::testing::session(), specs());
    assert_eq!(call(&e, json!({})).unwrap_err().code, ErrorCode::BadInput);
    let dir = tempfile::tempdir().unwrap();
    assert!(call(&e, json!({"project": dir.path()})).is_err(), "a folder that isn't a project is refused");
}

#[test]
fn the_tool_refuses_a_folder_outside_the_project() {
    let root = tempfile::tempdir().unwrap();
    let ws = Workspace::create(root.path(), "Port", "Port an app", TargetRef::None).unwrap();
    let e = Engine::shared(craft_anything_engine::testing::session(), specs());
    let outside = root.path().join("elsewhere");
    fs::create_dir(&outside).unwrap();
    for folder in [outside.display().to_string(), root.path().display().to_string()] {
        let err = call(&e, json!({"project": ws.root, "folder": folder})).unwrap_err();
        assert!(err.message.contains("isn't inside the project's folder"), "{}", err.message);
    }
}

#[test]
fn the_tool_needs_consent_since_it_lets_project_settings_run() {
    let spec = &specs()[0];
    assert_eq!(spec.id, "project_folder_trust");
    assert!(spec.effects.needs_consent(), "trusting a folder lets its own settings and hooks run");
}

#[test]
fn the_trust_error_names_its_folder_for_the_app() {
    let message = format!("{ASKS_PREFIX}C:/Users/a b/in herdr/game{ASKS_SUFFIX}\"craft game in herdr (workspace x\").");
    assert_eq!(asked_folder(&message), Some("C:/Users/a b/in herdr/game"), "a folder containing the suffix's words is kept whole");
    assert_eq!(asked_folder("herdr couldn't list its workspaces"), None);
}
