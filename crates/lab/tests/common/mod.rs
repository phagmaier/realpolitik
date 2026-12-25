use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use serde_json::Value;

pub fn run_lab(scenario: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_lab"))
        .arg("run")
        .arg(scenario)
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY")
        .output()
        .unwrap()
}

pub fn run_text(name: &str, text: &str) -> Output {
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}.json"));
    fs::write(&path, text).unwrap();
    run_lab(&path)
}

pub fn parse_results(output: Output) -> Vec<Value> {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

pub fn results(name: &str, scenario: &Value) -> Vec<Value> {
    parse_results(run_text(name, &scenario.to_string()))
}

pub fn refusal(result: &Value) -> &str {
    result["outcome"]["refused"]
        .as_str()
        .unwrap_or_else(|| panic!("expected a refusal, got {result}"))
}

pub fn assert_rejected(field: &str, output: Output) {
    let error = String::from_utf8(output.stderr).unwrap();
    assert!(!output.status.success(), "accepted a bad {field}");
    assert!(
        output.stdout.is_empty(),
        "printed results for a bad {field}"
    );
    assert!(error.contains(field), "{error:?} does not name {field}");
}
