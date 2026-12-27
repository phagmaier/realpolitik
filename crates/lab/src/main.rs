mod chart;
mod scenario;

use std::env;
use std::ffi::OsString;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use scenario::Scenario;
use serde::Serialize;
use session::Session;
use sim::{CityId, Content};
use worldgen::Plan;

const USAGE: &str = "usage: lab run <scenario> [--save <file> [--at-round <n>] | --autosave <file>]
       lab explain <scenario> --city <id>
       lab trace <scenario> [--round <n>]
       lab resume <save> [scenario]
       lab replay <save> [scenario]
       lab generate --seed <n> [--empires <n>]
Every command reads content/rules.json unless it is given --rules <file>.";
const SHIPPED_RULES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../content/rules.json");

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

fn parse_generation(args: &[OsString]) -> Option<(Plan, u64)> {
    let [name, seed_flag, seed, rest @ ..] = args else {
        return None;
    };
    if name != "generate" || seed_flag != "--seed" {
        return None;
    }
    let empires = match rest {
        [] => Plan::STANDARD.empires,
        [flag, n] if flag == "--empires" => n.to_str()?.parse().ok()?,
        _ => return None,
    };
    let plan = Plan {
        empires,
        ..Plan::STANDARD
    };
    Some((plan, seed.to_str()?.parse().ok()?))
}

fn generate(plan: Plan, seed: u64, rules: &Path) -> Result<(), String> {
    let content = Content::load(&checked_rules(rules)?)?;
    let world = worldgen::generate(plan, &content, seed).map_err(|e| e.to_string())?;
    let mut output = io::stdout().lock();
    write!(output, "{}", chart::describe(&world, &content)).map_err(|e| e.to_string())
}

fn take_rules(args: &mut Vec<OsString>) -> Option<PathBuf> {
    let Some(flag) = args.iter().position(|arg| arg == "--rules") else {
        return Some(SHIPPED_RULES.into());
    };
    let mut option = args.drain(flag..args.len().min(flag + 2));
    option.nth(1).map(PathBuf::from)
}

fn main() -> ExitCode {
    let mut args: Vec<_> = env::args_os().skip(1).collect();
    let rules = take_rules(&mut args);
    let generation = rules.as_deref().zip(parse_generation(&args));
    let done = if let Some((rules, (plan, seed))) = generation {
        generate(plan, seed, rules)
    } else if let Some((rules, (path, command))) = rules.as_deref().zip(parse(&args)) {
        run(path, command, rules)
    } else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    match done {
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

fn checked_rules(path: &Path) -> Result<String, String> {
    let text = fs::read_to_string(path).map_err(|e| e.to_string());
    text.and_then(|text| Content::load(&text).map(|_| text))
        .map_err(|e| format!("{}: {e}", path.display()))
}

fn run(path: &Path, command: Command<'_>, rules: &Path) -> Result<(), String> {
    let rules = checked_rules(rules)?;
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
