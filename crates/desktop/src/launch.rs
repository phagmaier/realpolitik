use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use eframe::egui::{
    Button, CentralPanel, Color32, Context, Frame, Key, RichText, Stroke, Ui, UiBuilder,
    ViewportCommand, vec2,
};

use crate::app::App;
use crate::desk::{Command, Desk, Link, Outcome, Reply, View};
use crate::pacing::OnePressPerFrame;
use crate::saves::Saves;
use crate::screens::{saves, setup};
use crate::settings::Settings;
use crate::theme;

const WIDTH: f32 = 560.0;
const REPLY_CHECK: Duration = Duration::from_millis(250);

pub struct Window {
    launch: Option<Launch>,
    game: Option<App>,
}

struct Launch {
    link: Link,
    saves: Saves,
    settings: Settings,
    seed: String,
    notice: Option<String>,
    waiting: Option<&'static str>,
    stopped: bool,
}

impl Window {
    pub fn open(ctx: &Context, rules: String, saves: Saves, settings: Settings) -> (Self, Desk) {
        theme::install(ctx);
        ctx.add_plugin(OnePressPerFrame::default());
        let waker = ctx.clone();
        let wake = Box::new(move || waker.request_repaint());
        let (desk, link) = Desk::open(rules, saves.folder(), wake);
        let launch = Launch {
            link,
            saves,
            settings,
            seed: String::new(),
            notice: None,
            waiting: None,
            stopped: false,
        };
        let window = Self {
            launch: Some(launch),
            game: None,
        };
        (window, desk)
    }

    pub fn game(&self) -> Option<&App> {
        self.game.as_ref()
    }
}

impl eframe::App for Window {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        if let Some(mut launch) = self.launch.take() {
            if let Some((view, reply)) = launch.receive() {
                self.game = Some(launch.hand_over(ui.ctx(), view, reply));
            } else {
                launch.show(ui);
                self.launch = Some(launch);
            }
        }
        if let Some(game) = &mut self.game {
            game.show(ui);
        }
    }
}

impl Launch {
    fn receive(&mut self) -> Option<(Arc<View>, Reply)> {
        match self.link.receive() {
            Ok(None) => return None,
            Ok(Some(reply)) => {
                if let Some(view) = &reply.view {
                    return Some((view.clone(), reply));
                }
                if let Outcome::Failed(problem) = reply.outcome {
                    self.notice = Some(problem);
                }
            }
            Err(problem) => {
                self.notice = Some(problem);
                self.stopped = true;
            }
        }
        self.waiting = None;
        None
    }

    fn hand_over(self, ctx: &Context, view: Arc<View>, reply: Reply) -> App {
        App::begin(ctx, self.link, self.saves, self.settings, view, reply)
    }

    fn is_free(&self) -> bool {
        self.waiting.is_none() && !self.stopped
    }

    fn send(&mut self, command: Command, waiting: &'static str) {
        if self.is_free() && self.link.send(command) {
            self.waiting = Some(waiting);
            self.notice = None;
        }
    }

    fn start(&mut self) {
        if let Ok(seed) = setup::seed_in(&self.seed) {
            let seed = seed.unwrap_or_else(setup::any_seed);
            self.send(Command::Start { seed }, "Making the world…");
        }
    }

    fn load(&mut self, path: Option<PathBuf>) {
        if let Some(path) = path {
            self.send(Command::Load(path), "Loading the game…");
        }
    }

    fn keyboard(&mut self, ctx: &Context) {
        let pressed = |key| ctx.input(|input| input.key_pressed(key));
        if pressed(Key::F11) {
            let full = ctx.input(|input| input.viewport().fullscreen == Some(true));
            ctx.send_viewport_cmd(ViewportCommand::Fullscreen(!full));
        }
        if pressed(Key::F9) {
            self.load(self.saves.quick());
        }
        if pressed(Key::Enter) && ctx.memory(|memory| memory.focused().is_none()) {
            self.start();
        }
    }

    fn show(&mut self, ui: &mut Ui) {
        self.keyboard(ui.ctx());
        if self.waiting.is_some() {
            ui.ctx().request_repaint_after(REPLY_CHECK);
        }
        let frame = Frame::new().fill(theme::SHADED_PAPER);
        CentralPanel::default().frame(frame).show(ui, |ui| {
            let area = ui.available_rect_before_wrap();
            let column = area.shrink2(vec2((area.width() - WIDTH) / 2.0, 14.0));
            ui.scope_builder(UiBuilder::new().max_rect(column), |ui| {
                ui.add_space(column.height() * 0.08);
                self.setup(ui);
                ui.add_space(24.0);
                self.saved_games(ui);
            });
        });
    }

    fn setup(&mut self, ui: &mut Ui) {
        ui.label(RichText::new("Realpolitik").font(theme::bold(44.0)));
        ui.label("Lead one empire against seven rivals, among sixteen city-states.");
        ui.label("A city cut off from your capital loses what the empire shares.");
        ui.add_space(20.0);
        let entered = ui.horizontal(|ui| setup::seed_field(ui, &mut self.seed));
        let chosen = setup::seed_in(&self.seed);
        match chosen {
            Ok(_) => ui.label(theme::quiet(
                "Leave it empty for a new world. The same seed makes the same world again.",
            )),
            Err(problem) => ui.label(theme::warning(problem)),
        };
        ui.add_space(8.0);
        let text = RichText::new(self.waiting.unwrap_or("Start a new game"))
            .font(theme::bold(18.0))
            .color(Color32::WHITE);
        let button = Button::new(text)
            .fill(theme::OWN)
            .stroke(Stroke::new(1.0, theme::OWN_PRESSED))
            .min_size(vec2(ui.available_width(), 46.0));
        let button = ui.add_enabled(self.is_free() && chosen.is_ok(), button);
        if button.clicked() || entered.inner {
            self.start();
        }
        match &self.notice {
            Some(notice) => ui.label(theme::warning(notice)),
            None => ui.label(theme::quiet("Enter does the same.")),
        };
        if let Some(problem) = self.settings.problem() {
            ui.label(theme::warning(problem));
        }
    }

    fn saved_games(&mut self, ui: &mut Ui) {
        if let Some(problem) = self.saves.problem() {
            ui.label(theme::warning(format!("Saving is off. {problem}")));
            return;
        }
        if self.saves.games().is_empty() {
            return;
        }
        ui.label(theme::heading("Saved games"));
        let chosen = saves::list(&self.saves, self.is_free(), ui.available_height(), ui);
        self.load(chosen);
    }
}
