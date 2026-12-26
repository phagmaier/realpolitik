use std::process::ExitCode;
use std::thread;

use desktop::{App, Saves, Settings};
use eframe::egui::ViewportBuilder;
use eframe::{NativeOptions, Renderer};

const REFERENCE_SIZE: [f32; 2] = [1128.0, 752.0];
const SMALLEST_SIZE: [f32; 2] = [960.0, 640.0];

fn main() -> ExitCode {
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
            let (app, desk) = App::open(&creation.egui_ctx, Saves::in_home(), Settings::in_home())?;
            let worker = thread::Builder::new().name("session".into());
            session = Some(worker.spawn(move || desk.serve())?);
            Ok(Box::new(app))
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
