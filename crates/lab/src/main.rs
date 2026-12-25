mod scenario;

use std::env;
use std::ffi::OsString;
use std::fs;
use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;

use scenario::Scenario;
use serde::Serialize;
use session::Session;
use sim::CityId;

const USAGE: &str = "usage: lab run <scenario> [--save <file> [--at-round <n>] | --autosave <file>]
       lab explain <scenario> --city <id>
       lab trace <scenario> [--round <n>]
       lab resume <save> [scenario]
       lab replay <save> [scenario]";

enum Command<'a> {
    Run {
        save: Option<&'a Path>,
        until: Option<u32>,
        autosave: Option<&'a Path>,
    },
    Explain(CityId),
    Trace(Option<u32>),
    Resume(Option<&'a Path>),
    Replay(Option<&'a Path>),
}

fn parse(args: &[OsString]) -> Option<(&Path, Command<'_>)> {
    let [name, path, flags @ ..] = args else {
        return None;
    };
    let command = match (name.to_str()?, flags) {
        ("run", []) => Command::Run {
            save: None,
            until: None,
            autosave: None,
        },
        ("run", [flag, file]) if flag == "--autosave" => Command::Run {
            save: None,
            until: None,
            autosave: Some(Path::new(file)),
        },
        ("run", [flag, file, rest @ ..]) if flag == "--save" => {
            let until = match rest {
                [] => None,
                [at, n] if at == "--at-round" => Some(n.to_str()?.parse().ok()?),
                _ => return None,
            };
            Command::Run {
                save: Some(Path::new(file)),
                until,
                autosave: None,
            }
        }
        ("explain", [flag, id]) if flag == "--city" => {
            Command::Explain(CityId(id.to_str()?.parse().ok()?))
        }
        ("trace", []) => Command::Trace(None),
        ("trace", [flag, n]) if flag == "--round" => {
            Command::Trace(Some(n.to_str()?.parse().ok()?))
        }
        ("resume", [] | [_]) => Command::Resume(flags.first().map(Path::new)),
        ("replay", [] | [_]) => Command::Replay(flags.first().map(Path::new)),
        _ => return None,
    };
    Some((Path::new(path), command))
}

fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let Some((path, command)) = parse(&args) else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    match run(path, command) {
        Ok(()) => ExitCode::SUCCESS,
        Err(problem) => {
            eprintln!("{problem}");
            ExitCode::FAILURE
        }
    }
}

fn scenario(path: &Path) -> Result<Scenario, String> {
    fs::read_to_string(path)
        .map_err(|e| e.to_string())
        .and_then(|text| Scenario::parse(&text))
        .map_err(|e| format!("{}: {e}", path.display()))
}

fn run(path: &Path, command: Command<'_>) -> Result<(), String> {
    let rules = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content/rules.json");
    let rules =
        fs::read_to_string(rules).map_err(|error| format!("content/rules.json: {error}"))?;
    let at_path = |problem| format!("{}: {problem}", path.display());
    match command {
        Command::Run {
            save,
            until,
            autosave,
        } => {
            let (session, results) = scenario(path)?
                .run(&rules, until, autosave)
                .map_err(at_path)?;
            if let Some(file) = save {
                session.save(file)?;
            }
            print(&results)
        }
        Command::Explain(id) => print(&scenario(path)?.explain(id, &rules).map_err(at_path)?),
        Command::Trace(round) => {
            let mut turns = scenario(path)?.trace(&rules).map_err(at_path)?;
            turns.retain(|turn| round.is_none_or(|n| n == turn.round));
            print(&turns)
        }
        Command::Resume(script) => {
            let mut session = Session::load(path, &rules).map_err(at_path)?;
            match script {
                Some(file) => print(&scenario(file)?.resume(&mut session)?),
                None => print(&session.world().observe()),
            }
        }
        Command::Replay(script) => {
            let session = Session::load(path, &rules).map_err(at_path)?;
            if let Some(file) = script {
                scenario(file)?.check(&session)?;
            }
            print(&session.replay(&rules)?)
        }
    }
    .map_err(|error| error.to_string())
}

fn print(results: &impl Serialize) -> io::Result<()> {
    let mut output = io::stdout().lock();
    serde_json::to_writer_pretty(&mut output, results)?;
    writeln!(output)
}
