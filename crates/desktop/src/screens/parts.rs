use std::sync::Arc;

use eframe::egui::{
    Align, Button, Color32, Galley, Label, Layout, Popup, Response, ScrollArea, Sense, TextStyle,
    TextWrapMode, Ui, WidgetText, vec2,
};
use sim::{Amount, CityView, LedgerLine, Quantity, Resource, ResourceKind, Stock, Yield};

use crate::desk::View;
use crate::symbols::{self, Symbol};
use crate::{theme, wording};

const STOCK: f32 = 6.0;
const POPUP_WIDTH: f32 = 260.0;
const POPUP_MARGIN: f32 = 24.0;

pub(super) fn icon(ui: &mut Ui, symbol: Symbol, radius: f32, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(radius * 2.0 + 2.0, radius * 2.0), Sense::hover());
    symbols::draw(ui.painter(), symbol, rect.center(), radius, color);
}

pub(super) fn named(response: Response, name: &str) -> Response {
    response.on_hover_text(name).accessible_name(name)
}

pub(super) fn opens_below(ui: &Ui, button: &Response, contents: impl FnOnce(&mut Ui)) {
    let height = ui.ctx().content_rect().bottom() - button.rect.bottom() - POPUP_MARGIN;
    Popup::from_toggle_button_response(button)
        .width(POPUP_WIDTH)
        .show(|ui| {
            ui.set_width(POPUP_WIDTH);
            ScrollArea::vertical()
                .id_salt(("below", button.id))
                .max_height(height)
                .min_scrolled_height(height)
                .show(ui, contents);
        });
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

pub(super) fn whole(ui: &Ui, text: impl Into<WidgetText>) -> Arc<Galley> {
    let whole = Some(TextWrapMode::Extend);
    text.into()
        .into_galley(ui, whole, f32::INFINITY, TextStyle::Body)
}

pub(super) fn next_in_row(ui: &mut Ui, gap: f32, width: f32) {
    let is_first = ui.cursor().left() <= ui.max_rect().left();
    if ui.available_size_before_wrap().x < gap + width {
        ui.end_row();
    } else if !is_first {
        ui.add_space(gap);
    }
}

fn stock(ui: &mut Ui, view: &View, resource: Resource, stock: &Stock, is_occupied: bool) {
    let name = wording::name(resource.id());
    let text = match stock.short {
        _ if !is_occupied => WidgetText::from(format!("{} {name}", stock.supply)),
        0 => format!("{} of {} {name} spare", stock.spare, stock.supply).into(),
        short => theme::warning(format!("{short} {name} too few")).into(),
    };
    let text = whole(ui, text);
    if ui.layout().main_wrap() {
        let width = 2.0 * STOCK + 2.0 + ui.spacing().item_spacing.x + text.size().x;
        next_in_row(ui, 8.0, width);
    }
    let symbol = symbols::of_resource(&view.book, resource);
    icon(ui, symbol, STOCK, theme::INK);
    ui.label(text);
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
            id if line.upkeep => format!("{} upkeep", wording::title(id)),
            id => wording::title(id),
        };
        let amount = match (line.amount, line.from) {
            (Amount::Flat(n), _) if n < 0 => format!("−{}", n.unsigned_abs()),
            (Amount::Flat(n), _) => format!("+{n}"),
            (Amount::Percent(n), None) if n < 0 => format!("−{}%", n.unsigned_abs()),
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
