use std::path::Path;
use std::process::ExitCode;
use std::{env, fs, thread};

use desktop::{SHIPPED_RULES, Saves, Settings, Window};
use eframe::egui::ViewportBuilder;
use eframe::{NativeOptions, Renderer};
use sim::Content;

const REFERENCE_SIZE: [f32; 2] = [1128.0, 752.0];
const SMALLEST_SIZE: [f32; 2] = [960.0, 640.0];
const LARGEST_HEAP_BLOCK: i32 = 32 << 20;
const FREE_MEMORY_KEPT: i32 = 256 << 20;
const USAGE: &str = "usage: desktop [--rules <file>]";

fn chosen_rules() -> Result<String, String> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    match args.as_slice() {
        [] => Ok(SHIPPED_RULES.into()),
        [flag, file] if flag == "--rules" => checked_rules(Path::new(file)),
        _ => Err(USAGE.into()),
    }
}

fn checked_rules(file: &Path) -> Result<String, String> {
    let text = fs::read_to_string(file).map_err(|e| e.to_string());
    text.and_then(|text| Content::load(&text).map(|_| text))
        .map_err(|e| format!("{}: {e}", file.display()))
}

fn keep_memory_between_frames() {
    let limits = [
        (libc::M_MMAP_THRESHOLD, LARGEST_HEAP_BLOCK),
        (libc::M_TRIM_THRESHOLD, FREE_MEMORY_KEPT),
    ];
    for (limit, bytes) in limits {
        let is_accepted = unsafe { libc::mallopt(limit, bytes) } == 1;
        debug_assert!(is_accepted);
    }
}

fn main() -> ExitCode {
    keep_memory_between_frames();
    let rules = match chosen_rules() {
        Ok(rules) => rules,
        Err(problem) => {
            eprintln!("{problem}");
            return ExitCode::from(2);
        }
    };
    let options = NativeOptions {
        viewport: ViewportBuilder::default()
            .with_title("Realpolitik")
            .with_app_id("realpolitik")
            .with_inner_size(REFERENCE_SIZE)
            .with_min_inner_size(SMALLEST_SIZE),
        renderer: Renderer::Glow,
        ..NativeOptions::default()
    };
    let mut session = None;
    let outcome = eframe::run_native(
        "realpolitik",
        options,
        Box::new(|creation| {
            let (saves, settings) = (Saves::in_home(), Settings::in_home());
            let (window, desk) = Window::open(&creation.egui_ctx, rules, saves, settings);
            let worker = thread::Builder::new().name("session".into());
            session = Some(worker.spawn(move || desk.serve())?);
            Ok(Box::new(window))
        }),
    );
    let finished = session.is_none_or(|worker| worker.join().is_ok());
    match outcome {
        Ok(()) if finished => ExitCode::SUCCESS,
        Ok(()) => ExitCode::FAILURE,
        Err(problem) => {
            eprintln!("cannot open the window: {problem}");
            ExitCode::FAILURE
        }
    }
}
