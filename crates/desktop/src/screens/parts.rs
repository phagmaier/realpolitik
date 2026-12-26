use eframe::egui::{Align, Button, Color32, Layout, Response, Sense, Ui, WidgetText, vec2};
use sim::{Amount, LedgerLine, Output, Quantity, Resource};

use crate::symbols::{self, Symbol};
use crate::{theme, wording};

pub(super) fn icon(ui: &mut Ui, symbol: Symbol, radius: f32, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(radius * 2.0 + 2.0, radius * 2.0), Sense::hover());
    symbols::draw(ui.painter(), symbol, rect.center(), radius, color);
}

pub(super) fn named(response: Response, name: &str) -> Response {
    response.on_hover_text(name).accessible_name(name)
}

pub(super) fn command(ui: &mut Ui, enabled: bool, label: &str, key: &str) -> Response {
    let mut button = Button::new(label).min_size(vec2(ui.available_width(), 28.0));
    if !key.is_empty() {
        button = button.shortcut_text(key);
    }
    ui.add_enabled(enabled, button).accessible_name(label)
}

pub(super) fn row(ui: &mut Ui, label: impl Into<WidgetText>, value: impl Into<WidgetText>) {
    ui.horizontal(|ui| {
        ui.label(label);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.label(value));
    });
}

pub(super) fn output_of(output: &Output, resource: Resource) -> Quantity {
    match resource {
        Resource::Food => output.food,
        Resource::Production => output.production,
        Resource::Gold => output.gold,
        Resource::Science => output.science,
        Resource::Culture => output.culture,
    }
}

pub(super) fn ledger(ui: &mut Ui, lines: &[LedgerLine], resource: Resource, total: Quantity) {
    let lines = lines.iter().filter(|line| line.resource == resource);
    let mut empty = true;
    for line in lines {
        empty = false;
        let source = match line.source.as_str() {
            "worked_tiles" => "Worked land".into(),
            id => wording::title(id),
        };
        let amount = match (line.amount, line.from) {
            (Amount::Flat(n), _) => format!("+{n}"),
            (Amount::Percent(n), None) => format!("+{n}%"),
            (Amount::Percent(n), Some(from)) => format!("{n}% of {}", wording::resource(from)),
        };
        row(ui, source, amount);
    }
    if empty {
        ui.label(theme::quiet("Nothing here yields this yet."));
    }
    row(
        ui,
        theme::strong("Each turn"),
        theme::strong(wording::signed(total)),
    );
}
