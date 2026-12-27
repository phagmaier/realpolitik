use eframe::egui::{Align, Button, Color32, Label, Layout, Response, Sense, Ui, WidgetText, vec2};
use sim::{Amount, CityView, LedgerLine, Quantity, Resource, ResourceKind, Stock, Yield};

use crate::desk::View;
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

fn is_strategic(view: &View, resource: Resource) -> bool {
    view.book.resource_kind(resource) == Some(ResourceKind::Strategic)
}

fn stock(ui: &mut Ui, view: &View, resource: Resource, stock: &Stock, is_occupied: bool) {
    let name = wording::name(resource.id());
    let text = match stock.short {
        _ if !is_occupied => WidgetText::from(format!("{} {name}", stock.supply)),
        0 => format!("{} of {} {name} spare", stock.spare, stock.supply).into(),
        short => theme::warning(format!("{short} {name} too few")).into(),
    };
    icon(
        ui,
        symbols::of_resource(&view.book, resource),
        6.0,
        theme::INK,
    );
    ui.add(Label::new(text).extend());
}

pub(super) fn empire_stocks(view: &View, ui: &mut Ui) {
    for (index, city) in view.observation.cities.iter().enumerate() {
        let pool = match index {
            0 => "Shared".into(),
            _ if city.connection.is_isolated() => format!("Only in {}", city.name),
            _ => continue,
        };
        let held = city.resources.iter();
        let mut held = held
            .filter(|(_, amounts)| amounts.supply + amounts.short > 0)
            .peekable();
        if held.peek().is_none() {
            continue;
        }
        ui.horizontal_wrapped(|ui| {
            ui.add(Label::new(theme::quiet(pool)).extend());
            for (&resource, amounts) in held {
                ui.add_space(8.0);
                stock(ui, view, resource, amounts, is_strategic(view, resource));
            }
        });
    }
}

pub(super) fn city_stocks(view: &View, ui: &mut Ui, city: &CityView) {
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        ui.horizontal(|ui| {
            let resources = city.resources.iter();
            for (&resource, amounts) in resources.filter(|(kind, _)| is_strategic(view, **kind)) {
                stock(ui, view, resource, amounts, true);
            }
        });
    });
}

pub(super) fn ledger(ui: &mut Ui, lines: &[LedgerLine], kind: Yield, total: Quantity) {
    let lines = lines.iter().filter(|line| line.of == kind);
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
            (Amount::Percent(n), Some(from)) => format!("{n}% of {}", wording::yield_name(from)),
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
