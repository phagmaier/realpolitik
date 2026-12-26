use eframe::egui::{Context, Event, Plugin, RawInput, Ui};
use std::mem::take;

#[derive(Default)]
pub(crate) struct OnePressPerFrame {
    waiting: Vec<Event>,
}

impl Plugin for OnePressPerFrame {
    fn debug_name(&self) -> &'static str {
        "one press per frame"
    }

    fn input_hook(&mut self, ctx: &Context, input: &mut RawInput) {
        let mut arrived = take(&mut self.waiting);
        arrived.append(&mut input.events);
        let mut held = ctx.input(|input| input.keys_down.clone());
        let first_press = arrived.iter().position(|event| match event {
            Event::PointerButton { .. } => true,
            Event::Key { key, pressed, .. } if *pressed => held.insert(*key),
            Event::Key { key, .. } => {
                held.remove(key);
                false
            }
            _ => false,
        });
        if let Some(index) = first_press {
            self.waiting = arrived.split_off(index + 1);
        }
        input.events = arrived;
    }

    fn on_begin_pass(&mut self, ui: &mut Ui) {
        if !self.waiting.is_empty() {
            ui.ctx().request_repaint();
        }
    }
}
