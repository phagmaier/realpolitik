use std::sync::Arc;

use eframe::egui::{Color32, FontId, Galley, Pos2, Rect, Shape, Vec2, pos2, vec2};
use sim::{CityView, Hex, Yield, Yields};

use super::{Atlas, FEATURE_ROW, MIDDLE_ROW, ROW_BELOW, UNIT_ROW, UNIT_SIZE};
use crate::banners::{Banner, Details, Facts, Mark, Work};
use crate::symbols::{self, Symbol};
use crate::{theme, wording};

const SMALLEST_TEXT: f32 = 13.0;
const LARGEST_PLATE_TEXT: f32 = 18.0;
const LARGEST_TEXT: f32 = 16.0;
const CITY_ROW: f32 = -0.6;
const PLATE_ROW: f32 = 0.52;
const PLATE_ROW_AFAR: f32 = 0.28;
const ARRIVAL_ROWS: [f32; 4] = [-0.55, -1.15, 0.65, 1.25];
const PADDING: f32 = 4.0;
const SMALLEST_PIP: f32 = 8.0;
const LARGEST_PIP: f32 = 11.0;
const PIP_GAP: f32 = 1.5;
const GROWTH_BAR: f32 = 3.0;
const GAP: f32 = 1.0;

pub(crate) fn yield_groups(yields: Yields) -> impl Iterator<Item = (Yield, u32)> {
    [
        (Yield::Food, yields.food),
        (Yield::Production, yields.production),
        (Yield::Gold, yields.gold),
        (Yield::Science, yields.science),
        (Yield::Culture, yields.culture),
    ]
    .into_iter()
    .filter(|&(_, count)| count > 0)
}

#[derive(Default)]
pub(super) struct Label {
    pub(super) bounds: Vec<Rect>,
    pub(super) shapes: Vec<Shape>,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Amount {
    Symbol,
    Citizens,
    Name,
    Growth,
    Everything,
}

impl Amount {
    const FROM_MOST: [Self; 5] = [
        Self::Everything,
        Self::Growth,
        Self::Name,
        Self::Citizens,
        Self::Symbol,
    ];
}

pub(super) struct Heading {
    pub(super) at: Hex,
    pub(super) text: String,
    pub(super) color: Color32,
}

impl Label {
    pub(super) fn is_clear_of(&self, taken: &[Rect]) -> bool {
        let touches = |bound: &Rect| taken.iter().any(|other| bound.intersects(*other));
        !self.bounds.iter().any(touches)
    }

    fn write(&mut self, at: Pos2, galley: Arc<Galley>, color: Color32) {
        self.shapes.push(Shape::galley(at, galley, color));
    }

    fn mark(&mut self, symbol: Symbol, center: Pos2, radius: f32, color: Color32) {
        self.shapes
            .extend(symbols::bold(symbol, center, radius, color));
    }

    fn plate(&mut self, rect: Rect, fill: Color32, edge: Color32) {
        self.shapes
            .push(Shape::rect_filled(rect.expand(1.0), 3.0, edge));
        self.shapes.push(Shape::rect_filled(rect, 2.0, fill));
        self.bounds.push(rect.expand(1.0));
    }
}

pub(super) fn bounds(labels: &[Label]) -> Vec<Rect> {
    let bounds = labels.iter().flat_map(|label| label.bounds.iter());
    bounds.copied().collect()
}

impl Atlas<'_> {
    fn text_size(&self, largest: f32) -> f32 {
        (self.place.radius * 0.36).clamp(SMALLEST_TEXT, largest)
    }

    fn written(&self, text: impl Into<String>, font: FontId, color: Color32) -> Arc<Galley> {
        self.painter.layout_no_wrap(text.into(), font, color)
    }

    pub(super) fn yields(&self, hex: Hex) -> Option<Label> {
        let seen = self.map().tiles.get(&hex)?;
        let groups: Vec<_> = yield_groups(seen.tile.yields).collect();
        if groups.is_empty() || self.has_city(hex) {
            return None;
        }
        let figures = self.shows_figures().then(|| self.figures(hex, &groups));
        let mut label = figures.flatten().unwrap_or_else(|| self.pips(hex, &groups));
        if self.road_runs_behind_yields(hex) {
            label.shapes.insert(0, self.backing(&label.bounds));
        }
        Some(label)
    }

    fn figures(&self, hex: Hex, groups: &[(Yield, u32)]) -> Option<Label> {
        let size = self.text_size(LARGEST_TEXT);
        let font = theme::bold(size);
        let symbol = size * 0.72;
        let gap = size * 0.24;
        let counts: Vec<_> = groups
            .iter()
            .map(|(_, count)| self.written(count.to_string(), font.clone(), theme::INK))
            .collect();
        let widths = counts.iter().map(|count| count.size().x + symbol + gap);
        let width = widths.sum::<f32>() - gap;
        if width > self.place.width() - 2.0 * GAP {
            return None;
        }
        let middle = self.place.offset(hex, 0.0, FEATURE_ROW);
        let height = counts[0].size().y;
        let whole = Rect::from_center_size(middle, vec2(width, height));
        let mut label = Label::default();
        label.bounds.push(whole);
        let mut left = whole.left();
        for (count, &(kind, _)) in counts.into_iter().zip(groups) {
            let end = left + count.size().x;
            label.write(pos2(left, whole.top()), count, theme::INK);
            let at = pos2(end + symbol / 2.0, middle.y);
            label.mark(symbols::of_yield(kind), at, symbol / 2.0, theme::INK);
            left = end + symbol + gap;
        }
        Some(label)
    }

    fn pips(&self, hex: Hex, groups: &[(Yield, u32)]) -> Label {
        let width = self.place.width() - 2.0 * GAP;
        let largest = (self.place.radius * 0.3).clamp(SMALLEST_PIP, LARGEST_PIP);
        let size = (width / groups.len() as f32 - PIP_GAP).clamp(SMALLEST_PIP, largest);
        let step = size + PIP_GAP;
        let in_a_row = (width / step).floor().max(1.0) as usize;
        let rows = groups.chunks(in_a_row);
        let middle = self.place.offset(hex, 0.0, FEATURE_ROW);
        let top = middle.y - step * (rows.len() as f32 - 1.0) / 2.0;
        let mut label = Label::default();
        for (row, groups) in rows.enumerate() {
            let left = middle.x - step * (groups.len() as f32 - 1.0) / 2.0;
            for (column, &(kind, _)) in groups.iter().enumerate() {
                let at = pos2(left + step * column as f32, top + step * row as f32);
                let symbol = symbols::of_yield(kind);
                label.mark(symbol, at, size / 2.0, theme::INK);
                label
                    .bounds
                    .push(Rect::from_center_size(at, Vec2::splat(size)));
            }
        }
        label
    }

    pub(super) fn price(&self, tile: Hex, city: &CityView) -> Label {
        let size = self.text_size(LARGEST_PLATE_TEXT);
        let price = wording::amount(city.purchase_cost);
        let price = self.written(price, FontId::proportional(size), theme::OWN);
        let symbol = size * 0.68;
        let whole = vec2(price.size().x + size * 0.1 + symbol, price.size().y);
        let whole = Rect::from_center_size(self.place.offset(tile, 0.0, MIDDLE_ROW), whole);
        let mut label = Label::default();
        label.bounds.push(whole);
        if self.has_road(tile) {
            label.shapes.push(self.backing(&label.bounds));
        }
        label.write(whole.min, price, theme::OWN);
        let coin = whole.right_center() - vec2(symbol / 2.0, 0.0);
        label.mark(symbols::GOLD, coin, symbol / 2.0, theme::OWN);
        label
    }

    pub(super) fn arrivals(&self, headings: &[Heading], names: &[Rect]) -> Vec<Label> {
        let mut taken = names.to_vec();
        let mut arrivals = Vec::new();
        for (index, heading) in headings.iter().enumerate() {
            let mut places = ARRIVAL_ROWS
                .map(|row| self.arrival(heading, row))
                .into_iter();
            let clear = places.find(|label| label.is_clear_of(&taken));
            let forced = || (index == 0).then(|| self.arrival(heading, ARRIVAL_ROWS[0]));
            if let Some(label) = clear.or_else(forced) {
                taken.extend(&label.bounds);
                arrivals.push(label);
            }
        }
        arrivals
    }

    fn arrival(&self, heading: &Heading, row: f32) -> Label {
        let font = theme::bold(self.text_size(LARGEST_PLATE_TEXT));
        let text = self.written(heading.text.as_str(), font, Color32::WHITE);
        let middle = self.place.offset(heading.at, 0.0, row);
        self.plate_with(middle, text, heading.color)
    }

    fn plate_with(&self, middle: Pos2, text: Arc<Galley>, fill: Color32) -> Label {
        let rect = Rect::from_center_size(middle, text.size() + vec2(12.0, 4.0));
        let mut label = Label::default();
        label.plate(rect, fill, theme::PAPER);
        label.write(rect.min + vec2(6.0, 2.0), text, Color32::WHITE);
        label
    }

    pub(super) fn banners(&self, banners: &[Banner], taken: &[Rect]) -> Vec<Label> {
        let mut taken = taken.to_vec();
        let place = |banner| {
            let most = self.most(banner);
            let amounts = Amount::FROM_MOST.into_iter();
            let mut labels = amounts
                .filter(|&amount| amount <= most)
                .map(|amount| self.banner(banner, amount));
            let label = labels
                .find(|label| label.is_clear_of(&taken))
                .unwrap_or_else(|| self.banner(banner, Amount::Symbol));
            taken.extend(&label.bounds);
            label
        };
        banners.iter().map(place).collect()
    }

    fn most(&self, banner: &Banner) -> Amount {
        let line = self.banner_text("0", theme::INK).size().y;
        let plate = match banner.facts {
            Facts::Own(_) => line + 2.0 + GROWTH_BAR,
            Facts::Foreign { .. } => line + 4.0,
        };
        let below = self.plate_middle(banner.at).y + plate / 2.0 + GAP + line + 2.0;
        let row_below = |row| self.place.offset(banner.at, 0.0, ROW_BELOW + row).y;
        let yields = row_below(FEATURE_ROW) - line / 2.0;
        if below > row_below(UNIT_ROW - UNIT_SIZE) {
            Amount::Name
        } else if self.shows_yields() && below > yields {
            Amount::Growth
        } else {
            Amount::Everything
        }
    }

    fn plate_middle(&self, city: Hex) -> Pos2 {
        let row = if self.shows_glyphs() {
            PLATE_ROW
        } else {
            PLATE_ROW_AFAR
        };
        self.place.offset(city, 0.0, row)
    }

    fn banner_text(&self, text: &str, color: Color32) -> Arc<Galley> {
        self.written(text, theme::bold(self.text_size(LARGEST_TEXT)), color)
    }

    fn banner(&self, banner: &Banner, amount: Amount) -> Label {
        let color = match banner.facts {
            Facts::Own(_) => theme::OWN,
            Facts::Foreign { .. } => theme::FOREIGN,
        };
        let mut label = match &banner.facts {
            _ if amount == Amount::Symbol => Label::default(),
            Facts::Own(details) => self.own_banner(banner, details, amount),
            Facts::Foreign { .. } if amount == Amount::Citizens => Label::default(),
            Facts::Foreign { owner } => self.foreign_banner(banner, owner, amount),
        };
        let row = match (self.shows_glyphs(), label.bounds.is_empty()) {
            (true, _) => Some(CITY_ROW),
            (false, true) => Some(0.0),
            (false, false) => None,
        };
        if let Some(row) = row {
            let at = self.place.offset(banner.at, 0.0, row);
            let radius = (self.place.radius * 0.3).max(7.0);
            label.mark(symbols::CITY, at, radius, color);
        }
        label
    }

    fn foreign_banner(&self, banner: &Banner, owner: &str, amount: Amount) -> Label {
        let font = theme::bold(self.text_size(LARGEST_PLATE_TEXT));
        let name = self.written(banner.name.as_str(), font, Color32::WHITE);
        let middle = self.plate_middle(banner.at);
        let mut label = self.plate_with(middle, name, theme::FOREIGN);
        if amount == Amount::Everything {
            let font = FontId::proportional(self.text_size(LARGEST_TEXT));
            let owner = self.written(owner, font, theme::FOREIGN);
            let top = label.bounds[0].bottom() + GAP;
            self.line_below(&mut label, pos2(middle.x, top), owner, None, theme::FOREIGN);
        }
        label
    }

    fn own_banner(&self, banner: &Banner, details: &Details, amount: Amount) -> Label {
        let citizens = self.banner_text(&details.citizens, theme::OWN);
        let line = citizens.size().y;
        let chip = citizens.size().x + 2.0 * PADDING;
        let name = (amount >= Amount::Name).then(|| self.banner_text(&banner.name, Color32::WHITE));
        let (mark, grown) = match &details.mark {
            Mark::Growth { turns, grown } if amount >= Amount::Growth => {
                (Some((symbols::FOOD, Some(turns))), Some(*grown))
            }
            Mark::Connection(Some(symbol)) => (Some((*symbol, None)), None),
            Mark::Growth { .. } | Mark::Connection(None) => (None, None),
        };
        let mark = mark.map(|(symbol, text)| {
            let text = text.map(|text| self.banner_text(text, Color32::WHITE));
            (symbol, text)
        });
        let symbol = self.text_size(LARGEST_TEXT) * 0.72;
        let name_width = name.as_ref().map_or(0.0, |it| it.size().x + 2.0 * PADDING);
        let mark_width = mark.as_ref().map_or(0.0, |(_, text)| {
            PADDING + symbol + text.as_ref().map_or(0.0, |text| 1.0 + text.size().x)
        });
        let bar = if grown.is_some() { GROWTH_BAR } else { 0.0 };
        let middle = self.plate_middle(banner.at);
        let size = vec2(chip + name_width + mark_width, line + 2.0 + bar);
        let plate = Rect::from_center_size(middle, size);
        let mut label = Label::default();
        let edge = if name.is_some() {
            theme::PAPER
        } else {
            theme::OWN
        };
        label.plate(plate, theme::OWN, edge);
        let bar = plate.with_min_y(plate.bottom() - bar);
        let chip = plate.with_max_x(plate.left() + chip).with_max_y(bar.top());
        label
            .shapes
            .push(Shape::rect_filled(chip, 2.0, theme::PAPER));
        let top = plate.top() + 1.0;
        label.write(pos2(plate.left() + PADDING, top), citizens, theme::OWN);
        let mut left = chip.right() + PADDING;
        if let Some(name) = name {
            let end = left + name.size().x;
            label.write(pos2(left, top), name, Color32::WHITE);
            left = end + PADDING;
        }
        if let Some((shape, text)) = mark {
            let center = pos2(left + symbol / 2.0, top + line / 2.0);
            label.mark(shape, center, symbol / 2.0, Color32::WHITE);
            if let Some(text) = text {
                label.write(pos2(left + symbol + 1.0, top), text, Color32::WHITE);
            }
        }
        if let Some(grown) = grown {
            let grown = bar.with_max_x(bar.left() + bar.width() * grown);
            for (bar, color) in [(bar, theme::OWN_PRESSED), (grown, theme::MARKED)] {
                label.shapes.push(Shape::rect_filled(bar, 0.0, color));
            }
        }
        if amount == Amount::Everything {
            let top = pos2(middle.x, plate.bottom() + GAP);
            self.work(&mut label, top, &details.work);
        }
        label
    }

    fn work(&self, label: &mut Label, top: Pos2, work: &Work) {
        let (name, turns, ink) = match work {
            Work::Nothing => ("Nothing queued", None, theme::WARNING),
            Work::Underway { name, turns } => (name.as_str(), turns.as_ref(), theme::INK),
        };
        let size = self.text_size(LARGEST_TEXT);
        let font = match work {
            Work::Nothing => theme::bold(size),
            Work::Underway { .. } => FontId::proportional(size),
        };
        let name = self.written(name, font, ink);
        let turns = turns.map(|turns| self.banner_text(turns, ink));
        self.line_below(label, top, name, turns, theme::OWN);
    }

    fn line_below(
        &self,
        label: &mut Label,
        top: Pos2,
        text: Arc<Galley>,
        figure: Option<Arc<Galley>>,
        edge: Color32,
    ) {
        let gap = self.text_size(LARGEST_TEXT) * 0.4;
        let extra = figure.as_ref().map_or(0.0, |figure| gap + figure.size().x);
        let inner = vec2(text.size().x + extra, text.size().y);
        let plate = Rect::from_min_size(
            pos2(top.x - inner.x / 2.0 - PADDING, top.y),
            inner + vec2(2.0 * PADDING, 2.0),
        );
        label.plate(plate.shrink(1.0), theme::PAPER, edge);
        let start = plate.min + vec2(PADDING, 1.0);
        let end = start + vec2(text.size().x + gap, 0.0);
        label.write(start, text, theme::INK);
        if let Some(figure) = figure {
            label.write(end, figure, theme::INK);
        }
    }
}
