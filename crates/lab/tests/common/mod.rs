pub mod closed_pass;
pub mod frontier;

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use serde_json::Value;

pub const SHIPPED: &str = include_str!("../../../../content/rules.json");
pub const RULES: &str = include_str!("../../../../scenarios/rules/first-cities.json");
pub const RULES_FILE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../scenarios/rules/first-cities.json"
);

pub fn lab() -> Command {
    lab_with(Path::new(RULES_FILE))
}

pub fn lab_with(rules: &Path) -> Command {
    let mut lab = Command::new(env!("CARGO_BIN_EXE_lab"));
    lab.arg("--rules")
        .arg(rules)
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY");
    lab
}

pub fn run_lab(scenario: &Path) -> Output {
    lab().arg("run").arg(scenario).output().unwrap()
}

pub fn run_text(name: &str, text: &str) -> Output {
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}.json"));
    fs::write(&path, text).unwrap();
    run_lab(&path)
}

pub fn printed(output: Output) -> Value {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

pub fn parse_results(output: Output) -> Vec<Value> {
    serde_json::from_value(printed(output)).unwrap()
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
