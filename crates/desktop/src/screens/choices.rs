use std::sync::Arc;

use eframe::egui::{Button, Color32, FontId, Galley, Key, Response, Ui, pos2, vec2};
use sim::{CityView, Product, ProductKind, Purchase, Quantity, Refusal, Yield};

use super::parts;
use crate::app::{Action, App};
use crate::changes::{self, Figure};
use crate::desk::View;
use crate::{symbols, theme, wording};

pub(crate) const BUY_KEYS: [Key; 3] = [Key::H, Key::J, Key::K];
const ROW_HEIGHT: f32 = 24.0;
const LINE_HEIGHT: f32 = 17.0;
const ROW_GAP: f32 = 3.0;
const TEXT: f32 = 15.0;
const PADDING: f32 = 8.0;
const KEY_WIDTH: f32 = 14.0;
const TIME_WIDTH: f32 = 60.0;
const PRICE_WIDTH: f32 = 74.0;
const SYMBOL_RADIUS: f32 = 5.5;
const SYMBOL_GAP: f32 = 3.0;
const FIGURE_GAP: f32 = 8.0;

pub(crate) fn options<'a>(
    view: &'a View,
    city: &'a CityView,
) -> Vec<(Product<'a>, Option<Refusal>)> {
    let mut options: Vec<_> = view
        .book
        .offers(city, &view.observation.effects)
        .filter(|(_, refusal)| !matches!(refusal, Some(Refusal::AlreadyBuilt(_))))
        .filter(|(product, _)| {
            product.kind != ProductKind::Building || !city.queue.iter().any(|id| id == product.id)
        })
        .collect();
    options.sort_by_key(|(product, refusal)| {
        let kind = match product.kind {
            ProductKind::Unit(_) => 0,
            ProductKind::Building => 1,
            ProductKind::Process => 2,
        };
        (refusal.is_some(), kind, product.cost, product.id)
    });
    options
}

pub(crate) fn units_for_sale<'a>(view: &'a View, city: &'a CityView) -> Vec<Purchase<'a>> {
    let mut units = view.observation.purchases(&view.book, city);
    units.retain(|purchase| matches!(purchase.product.kind, ProductKind::Unit(_)));
    units.sort_by_key(|purchase| (purchase.price, purchase.product.id));
    units
}

fn price_tag(app: &App, ui: &mut Ui, index: usize, purchase: &Purchase) -> bool {
    let id = purchase.product.id;
    let price = wording::amount(purchase.price);
    let allowed = purchase.refusal.is_none() && app.accepts_orders();
    let key = BUY_KEYS.get(index).map_or("", |key| key.name());
    let tag = Button::new(()).min_size(vec2(PRICE_WIDTH, ROW_HEIGHT));
    let tag = ui.add_enabled(allowed, tag);
    let ink = ui.style().interact(&tag).text_color();
    let ink = if allowed { ink } else { theme::SOFT_INK };
    let write = |x: f32, text: &str, font: FontId, ink: Color32| {
        let text = ui.painter().layout_no_wrap(text.into(), font, ink);
        let at = pos2(x, tag.rect.center().y - text.size().y / 2.0);
        let end = x + text.size().x;
        ui.painter().galley(at, text, ink);
        end
    };
    let left = tag.rect.left() + PADDING;
    let left = write(left, key, theme::bold(TEXT), theme::SOFT_INK) + PADDING;
    let end = write(left, &price, FontId::proportional(TEXT), ink);
    let center = pos2(end + SYMBOL_GAP + SYMBOL_RADIUS, tag.rect.center().y);
    let gold = symbols::of_yield(Yield::Gold);
    symbols::draw(ui.painter(), gold, center, SYMBOL_RADIUS, ink);

    let name = format!("Buy {} for {price} gold", wording::one(id));
    let mut hint = format!("{name}. It arrives now and moves next turn.");
    if let Some(refusal) = &purchase.refusal {
        hint = format!("{name}: {}", wording::refusal(refusal).to_lowercase());
    }
    let tag = tag.accessible_name(name).on_disabled_hover_text(&hint);
    tag.on_hover_text(hint).clicked()
}

pub(super) fn show(app: &App, ui: &mut Ui, city: &CityView, actions: &mut Vec<Action>) {
    ui.horizontal(|ui| {
        ui.label(theme::strong("Add to the queue"));
        parts::city_stocks(&app.view, ui, city);
    });
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = ROW_GAP;
        rows(app, ui, city, actions);
    });
}

fn rows(app: &App, ui: &mut Ui, city: &CityView, actions: &mut Vec<Action>) {
    let view = &app.view;
    let for_sale = units_for_sale(view, city);
    let mut locked = Vec::new();
    for (index, (product, refusal)) in options(view, city).into_iter().enumerate() {
        let name = wording::title(product.id);
        match refusal {
            Some(Refusal::Locked(technology)) => {
                locked.push(format!("{name} ({})", wording::title(&technology)));
            }
            Some(refusal) => {
                let text = format!("{name}: {}", wording::refusal(&refusal));
                ui.label(theme::quiet(text))
                    .on_hover_text(rules(view, product));
            }
            None => {
                let mut sold = for_sale.iter().enumerate();
                let sold = sold.find(|(_, purchase)| purchase.product.id == product.id);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = ROW_GAP;
                    let beside = sold.map_or(0.0, |_| ROW_GAP + PRICE_WIDTH);
                    let width = ui.available_width() - beside;
                    if choice(app, ui, city, product, index, width) {
                        actions.push(Action::Enqueue(product.id.to_owned()));
                    }
                    if let Some((index, purchase)) = sold
                        && price_tag(app, ui, index, purchase)
                    {
                        actions.push(Action::BuyUnit(city.city, product.id.to_owned()));
                    }
                });
            }
        }
    }
    if !locked.is_empty() {
        let text = format!("Research first: {}.", locked.join(", "));
        ui.label(theme::quiet(text));
    }
}

fn rules(view: &View, product: Product) -> String {
    let converts = product.kind == ProductKind::Process;
    let cost = product
        .cost
        .map(|cost| format!("Costs {} production", wording::amount(cost)));
    let needs = product.needs.map(|resource| {
        let name = wording::name(resource.id());
        format!("Occupies 1 {name} from when it is queued until it is gone")
    });
    let upkeep = match product.kind {
        ProductKind::Unit(_) => changes::upkeep_of_units(view, 1),
        _ => view.book.building_upkeep(product.id),
    };
    let upkeep = (upkeep > Quantity::default())
        .then(|| format!("Upkeep {} gold each turn", wording::amount(upkeep)));
    let effects = view.book.effects(product.id).iter();
    let effects = effects.map(|effect| wording::effect(effect, converts));
    let costs = cost.into_iter().chain(upkeep).chain(needs);
    let lines: Vec<_> = costs.chain(effects).collect();
    lines.join("\n")
}

fn choice(
    app: &App,
    ui: &mut Ui,
    city: &CityView,
    product: Product,
    index: usize,
    width: f32,
) -> bool {
    let view = &app.view;
    let name = wording::title(product.id);
    let time = match product.cost {
        Some(_) => wording::estimate(view.book.turns_to_finish(city, product.id)),
        None => "ongoing".into(),
    };
    let prospect = view
        .observation
        .preview_product(&view.book, city, product.id);
    let promised = |prospect| changes::promised(view, product.kind, prospect);
    let figures = prospect.as_ref().map(promised).unwrap_or_default();
    let nothing_yet = figures.is_empty() && product.kind == ProductKind::Building;
    let nothing_yet = nothing_yet.then_some("no change yet");
    let mut words = vec![time.clone()];
    words.extend(figures.iter().map(Figure::words));
    words.extend(nothing_yet.map(String::from));
    let row = Row {
        key: (index < 9).then(|| (index + 1).to_string()),
        name: &name,
        time: &time,
        figures,
        nothing_yet,
    };
    let button = ui
        .add_enabled_ui(app.accepts_orders(), |ui| row.show(ui, width))
        .inner
        .accessible_name(format!("Add {name}"));
    ui.ctx().accesskit_node_builder(button.id, |node| {
        node.set_description(words.join(", "));
    });
    button.on_hover_text(rules(view, product)).clicked()
}

struct Row<'a> {
    key: Option<String>,
    name: &'a str,
    time: &'a str,
    figures: Vec<Figure>,
    nothing_yet: Option<&'a str>,
}

impl Row<'_> {
    fn show(self, ui: &mut Ui, width: f32) -> Response {
        let written_in = |text: &str, font: FontId| {
            let text = text.to_owned();
            ui.painter()
                .layout_no_wrap(text, font, Color32::PLACEHOLDER)
        };
        let written = |text: &str, size: f32| written_in(text, FontId::proportional(size));
        let name = written(self.name, TEXT);
        let time = written(self.time, TEXT);
        let key = self.key.map(|key| written_in(&key, theme::bold(TEXT)));
        let nothing_yet = self.nothing_yet.map(|text| written(text, 13.0));
        let figures: Vec<_> = self
            .figures
            .iter()
            .map(|figure| (written(&figure.amount, TEXT), figure.symbol))
            .collect();
        let width_of = |amount: &Galley| amount.size().x + SYMBOL_GAP + 2.0 * SYMBOL_RADIUS;

        let start = PADDING + KEY_WIDTH;
        let beside_name = width - PADDING - TIME_WIDTH;
        let taken = figures
            .iter()
            .map(|(amount, _)| FIGURE_GAP + width_of(amount));
        let fits = start + name.size().x + taken.sum::<f32>() <= beside_name;
        let right = if fits { beside_name } else { width - PADDING };
        let mut lines = vec![Vec::new()];
        let mut left = right;
        for (amount, symbol) in figures.into_iter().rev() {
            let wide = width_of(&amount);
            if left - wide < start && left < right {
                lines.push(Vec::new());
                left = right;
            }
            left -= wide;
            lines.last_mut().unwrap().push((left, amount, symbol));
            left -= FIGURE_GAP;
        }
        lines.reverse();

        let extra = if fits { 0 } else { lines.len() };
        let height = ROW_HEIGHT + LINE_HEIGHT * extra as f32;
        let button = ui.add(Button::new(()).min_size(vec2(width, height)));
        let ink = ui.style().interact(&button).text_color();
        let corner = button.rect.min;
        let write = |x: f32, line: usize, text: Arc<Galley>, ink| {
            let middle = ROW_HEIGHT / 2.0 + LINE_HEIGHT * line as f32;
            let at = corner + vec2(x, middle - text.size().y / 2.0);
            ui.painter().galley(at, text, ink);
            corner.y + middle
        };
        if let Some(key) = key {
            write(PADDING, 0, key, theme::SOFT_INK);
        }
        write(start, 0, name, ink);
        write(width - PADDING - time.size().x, 0, time, ink);
        if let Some(text) = nothing_yet {
            write(beside_name - text.size().x, 0, text, theme::SOFT_INK);
        }
        for (line, figures) in lines.into_iter().enumerate() {
            for (x, amount, symbol) in figures {
                let end = x + amount.size().x + SYMBOL_GAP + SYMBOL_RADIUS;
                let middle = write(x, line + usize::from(!fits), amount, ink);
                let center = pos2(corner.x + end, middle);
                symbols::draw(ui.painter(), symbol, center, SYMBOL_RADIUS, ink);
            }
        }
        button
    }
}
