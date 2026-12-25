mod scenario;

use std::env;
use std::fs;
use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;

use scenario::{Scenario, StepResult};

const USAGE: &str = "usage: lab run <scenario.json>";

fn main() -> ExitCode {
    let arguments: Vec<_> = env::args_os().skip(1).collect();
    let [command, path] = arguments.as_slice() else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    if command != "run" {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    }

    let path = Path::new(path);
    match run(path) {
        Ok(()) => ExitCode::SUCCESS,
        Err(problem) => {
            eprintln!("{}: {problem}", path.display());
            ExitCode::FAILURE
        }
    }
}

fn run(path: &Path) -> Result<(), String> {
    let text = fs::read_to_string(path).map_err(|error| error.to_string())?;
    let results = Scenario::parse(&text)?.run();
    print(&results).map_err(|error| error.to_string())
}

fn print(results: &[StepResult]) -> io::Result<()> {
    let mut output = io::stdout().lock();
    serde_json::to_writer_pretty(&mut output, results)?;
    writeln!(output)
}
