mod scenario;

use std::env;
use std::fs;
use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;

use scenario::Scenario;
use serde::Serialize;
use sim::{CityId, Content};

const USAGE: &str = "usage: lab run <scenario.json> | lab explain <scenario.json> --city <id>";

fn main() -> ExitCode {
    let arguments: Vec<_> = env::args_os().skip(1).collect();
    let (path, city) = match arguments.as_slice() {
        [command, path] if command == "run" => (path, None),
        [command, path, flag, id] if command == "explain" && flag == "--city" => {
            let Some(id) = id.to_str().and_then(|s| s.parse().ok()) else {
                eprintln!("{USAGE}");
                return ExitCode::from(2);
            };
            (path, Some(CityId(id)))
        }
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };

    let path = Path::new(path);
    match run(path, city) {
        Ok(()) => ExitCode::SUCCESS,
        Err(problem) => {
            eprintln!("{}: {problem}", path.display());
            ExitCode::FAILURE
        }
    }
}

fn run(path: &Path, city: Option<CityId>) -> Result<(), String> {
    let text = fs::read_to_string(path).map_err(|error| error.to_string())?;
    let rules = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content/rules.json");
    let content = fs::read_to_string(rules)
        .map_err(|error| error.to_string())
        .and_then(|data| Content::load(&data))
        .map_err(|error| format!("content/rules.json: {error}"))?;
    let scenario = Scenario::parse(&text, content)?;
    match city {
        Some(id) => print(&scenario.explain(id).map_err(|error| error.to_string())?),
        None => print(&scenario.run()),
    }
    .map_err(|error| error.to_string())
}

fn print(results: &impl Serialize) -> io::Result<()> {
    let mut output = io::stdout().lock();
    serde_json::to_writer_pretty(&mut output, results)?;
    writeln!(output)
}
