use std::collections::BTreeSet;
use std::sync::Arc;

use eframe::egui::{
    Align2, Color32, CornerRadius, FontId, Galley, Painter, Pos2, Rect, Shape, Stroke, StrokeKind,
    Vec2, pos2, vec2,
};
use sim::{ActorId, CityView, Hex, Journeys, MapView, Resource, Unit, UnitId, UnitKind, Yields};

use crate::app::Walk;
use crate::banners::{self, Details, Facts, Work};
use crate::camera::{EAST, Projection, SIDES, WEST, neighbor};
use crate::citizens::Move;
use crate::desk::View;
use crate::symbols::{self, Symbol};
use crate::{theme, wording};

const FOG: f32 = 0.6;
const SMALLEST_LABEL: f32 = 13.0;
const LARGEST_LABEL: f32 = 18.0;

const FEATURE_ROW: f32 = -0.44;
const CITY_ROW: f32 = -0.6;
const MIDDLE_ROW: f32 = 0.12;
const GARRISON_ROW: f32 = -0.06;
const PLATE_ROW: f32 = 0.52;
const UNIT_ROW: f32 = 0.3;
const FOOT_ROW: f32 = 0.7;
const UNIT_COLUMN: f32 = 0.38;
const UNIT_SIZE: f32 = 0.3;
const PLATE_REACH: u32 = 2;
const ROW_BELOW: f32 = 1.5;

const LARGEST_BANNER: f32 = 16.0;
const BANNER_PADDING: f32 = 4.0;
const GROWTH_BAR: f32 = 3.0;

pub(crate) struct Scene<'a> {
    pub(crate) view: &'a View,
    pub(crate) cursor: Hex,
    pub(crate) hover: Option<Hex>,
    pub(crate) unit: Option<&'a Unit>,
    pub(crate) journeys: Option<&'a Journeys>,
    pub(crate) city: Option<&'a CityView>,
    pub(crate) citizen: Option<Move>,
    pub(crate) skipped: &'a BTreeSet<UnitId>,
    pub(crate) walk: Option<&'a Walk>,
    pub(crate) show_yields: bool,
}

struct Atlas<'a> {
    painter: &'a Painter,
    place: Projection,
    scene: &'a Scene<'a>,
}

pub(crate) fn paint(painter: &Painter, place: Projection, scene: &Scene) {
    let atlas = Atlas {
        painter,
        place,
        scene,
    };
    painter.rect_filled(place.area, 0.0, theme::SHADED_PAPER);
    let shown: Vec<_> = place.hexes(atlas.map().size).collect();
    for &hex in &shown {
        atlas.land(hex);
    }
    atlas.rivers();
    atlas.borders();
    for &hex in &shown {
        atlas.improvement(hex);
    }
    if let Some(city) = scene.city {
        atlas.citizens(city);
    } else {
        atlas.reach();
    }
    if atlas.shows_yields() {
        for &hex in shown.iter().filter(|&&hex| !atlas.has_city(hex)) {
            atlas.yields(hex);
        }
    }
    atlas.outline(scene.cursor, 0.94, Stroke::new(2.0, theme::INK));
    if let Some(hover) = scene.hover {
        atlas.outline(hover, 0.9, Stroke::new(1.0, theme::INK));
    }
    if let Some(unit) = scene.unit {
        atlas.outline(unit.at, 0.86, Stroke::new(3.0, theme::MARKED));
        atlas.routes();
    }
    atlas.cities();
    match scene.city {
        Some(city) => atlas.prices(city),
        None => atlas.units(),
    }
}

pub(crate) fn yield_groups(yields: Yields) -> impl Iterator<Item = (Resource, u32)> {
    [
        (Resource::Food, yields.food),
        (Resource::Production, yields.production),
        (Resource::Gold, yields.gold),
        (Resource::Science, yields.science),
        (Resource::Culture, yields.culture),
    ]
    .into_iter()
    .filter(|&(_, count)| count > 0)
}

fn faded(color: Color32) -> Color32 {
    color.lerp_to_gamma(theme::UNCHARTED, FOG)
}

impl<'a> Atlas<'a> {
    fn map(&self) -> &'a MapView {
        &self.scene.view.observation.map
    }

    fn shows_yields(&self) -> bool {
        self.scene.show_yields || self.scene.city.is_some()
    }

    fn has_city(&self, hex: Hex) -> bool {
        let observation = &self.scene.view.observation;
        let seen = self.map().tiles.get(&hex);
        observation.cities.iter().any(|city| city.at == hex)
            || seen.is_some_and(|seen| seen.foreign_city.is_some())
    }

    fn is_beside_a_city(&self, hex: Hex) -> bool {
        let size = self.map().size;
        let mut beside = [EAST, WEST].into_iter();
        beside.any(|side| neighbor(hex, side, size).is_some_and(|at| self.has_city(at)))
    }

    fn yield_size(&self) -> f32 {
        (self.place.radius * 0.36).clamp(10.0, 16.0)
    }

    fn label_size(&self) -> f32 {
        (self.place.radius * 0.4).clamp(SMALLEST_LABEL, LARGEST_LABEL)
    }

    fn outline(&self, hex: Hex, scale: f32, stroke: Stroke) {
        let corners = self.place.corners_scaled(hex, scale);
        self.painter
            .add(Shape::closed_line(corners.to_vec(), stroke));
    }

    fn land(&self, hex: Hex) {
        let corners = self.place.corners(hex);
        let grid = Stroke::new(1.0, theme::RULE.gamma_multiply(0.7));
        let Some(seen) = self.map().tiles.get(&hex) else {
            self.painter.add(Shape::convex_polygon(
                corners.to_vec(),
                theme::UNCHARTED,
                grid,
            ));
            return;
        };
        let visible = self.map().visible.contains(&hex);
        let shade = |color: Color32| if visible { color } else { faded(color) };
        let fill = theme::land(seen.tile.terrain);
        self.painter
            .add(Shape::convex_polygon(corners.to_vec(), shade(fill), grid));
        if !visible {
            self.hatch(hex);
        }
        if !self.shows_yields() && !self.has_city(hex) {
            let ink = fill.lerp_to_gamma(theme::INK, 0.55);
            symbols::sketch(
                self.painter,
                symbols::of_terrain(seen.tile.terrain),
                self.place.offset(hex, 0.0, FEATURE_ROW),
                self.place.radius * 0.34,
                shade(ink),
            );
        }
    }

    fn improvement(&self, hex: Hex) {
        let seen = self.map().tiles.get(&hex);
        let Some(improvement) = seen.and_then(|seen| seen.tile.improvement) else {
            return;
        };
        let visible = self.map().visible.contains(&hex);
        let shade = |color: Color32| if visible { color } else { faded(color) };
        let at = self.place.offset(hex, 0.0, FOOT_ROW);
        let radius = self.place.radius * 0.18;
        self.painter
            .circle_filled(at, radius * 1.35, shade(theme::PAPER));
        symbols::draw(
            self.painter,
            symbols::of_improvement(improvement),
            at,
            radius,
            shade(theme::INK),
        );
    }

    fn hatch(&self, hex: Hex) {
        let center = self.place.center_of(hex);
        let reach = self.place.radius * 0.8;
        let along = Vec2::angled(-std::f32::consts::FRAC_PI_4);
        let stroke = Stroke::new(1.0, theme::SOFT_INK.gamma_multiply(0.28));
        for step in -2..=2 {
            let away = reach * 0.4 * step as f32;
            let half = (reach * reach - away * away).sqrt();
            let middle = center + along.rot90() * away;
            self.painter
                .line_segment([middle - along * half, middle + along * half], stroke);
        }
    }

    fn rivers(&self) {
        let stroke = Stroke::new((self.place.radius * 0.13).max(2.0), theme::RIVER);
        for &[bank, other] in &self.map().rivers {
            if let Some([from, to]) = self.shared_edge(bank, other, 1.0) {
                self.painter.line_segment([from, to], stroke);
                for end in [from, to] {
                    self.painter
                        .circle_filled(end, stroke.width / 2.0, stroke.color);
                }
            }
        }
    }

    fn shared_edge(&self, hex: Hex, other: Hex, scale: f32) -> Option<[Pos2; 2]> {
        let size = self.map().size;
        let side = (0..SIDES).find(|&side| neighbor(hex, side, size) == Some(other))?;
        Some(self.edge(hex, side, scale))
    }

    fn edge(&self, hex: Hex, side: usize, scale: f32) -> [Pos2; 2] {
        let corners = self.place.corners_scaled(hex, scale);
        [corners[side], corners[(side + 1) % SIDES]]
    }

    fn borders(&self) {
        let observation = &self.scene.view.observation;
        let own: BTreeSet<_> = observation
            .cities
            .iter()
            .flat_map(|city| city.territory.iter().copied())
            .collect();
        let width = (self.place.radius * 0.09).max(2.0);
        self.border(&own, |edge| {
            self.painter
                .line_segment(edge, Stroke::new(width, theme::OWN));
        });
        let owned_by = |owner: ActorId| {
            let tiles = self.map().tiles.iter();
            tiles
                .filter(move |(_, seen)| seen.foreign_owner == Some(owner))
                .map(|(&at, _)| at)
        };
        let owners = self
            .map()
            .tiles
            .values()
            .filter_map(|seen| seen.foreign_owner);
        for owner in owners.collect::<BTreeSet<_>>() {
            self.border(&owned_by(owner).collect(), |edge| {
                self.painter.extend(Shape::dashed_line(
                    &edge,
                    Stroke::new(width, theme::FOREIGN),
                    self.place.radius * 0.22,
                    self.place.radius * 0.14,
                ));
            });
        }
    }

    fn border(&self, land: &BTreeSet<Hex>, draw: impl Fn([Pos2; 2])) {
        for &hex in land {
            for side in 0..SIDES {
                let beyond = neighbor(hex, side, self.map().size);
                if !beyond.is_some_and(|at| land.contains(&at)) {
                    draw(self.edge(hex, side, 0.95));
                }
            }
        }
    }

    fn reach(&self) {
        let (Some(unit), Some(journeys)) = (self.scene.unit, self.scene.journeys) else {
            return;
        };
        for (hex, turns) in journeys.destinations() {
            if turns > 0 || hex == unit.at {
                continue;
            }
            if journeys.is_uncertain(hex) {
                self.dotted(&self.place.corners_scaled(hex, 0.84), 1.0, theme::OWN);
            } else {
                self.painter.add(Shape::convex_polygon(
                    self.place.corners_scaled(hex, 0.86).to_vec(),
                    Color32::WHITE.gamma_multiply(0.38),
                    Stroke::new(1.5, theme::OWN),
                ));
            }
        }
    }

    fn dotted(&self, path: &[Pos2], radius: f32, color: Color32) {
        let mut path = path.to_vec();
        if path.len() == SIDES {
            path.push(path[0]);
        }
        let dots = Shape::dotted_line(&path, color, radius * 4.0, radius);
        self.painter.extend(dots);
    }

    fn routes(&self) {
        let (Some(unit), Some(journeys)) = (self.scene.unit, self.scene.journeys) else {
            return;
        };
        let target = self.scene.hover.unwrap_or(self.scene.cursor);
        let walk = self.scene.walk;
        let considered = walk.is_none_or(|walk| walk.to != target) && target != unit.at;
        let turns = journeys.turns(target).filter(|_| considered);
        if let Some(walk) = walk {
            if let Some(ways) = &walk.ways {
                self.route(unit, ways, walk.to, theme::OWN);
            }
            self.flag(walk.to);
            if turns.is_none() || target.distance(walk.to) > PLATE_REACH {
                self.arrival(walk.to, &wording::turns_left(walk), theme::OWN);
            }
        }
        if let Some(turns) = turns {
            let end = self.route(unit, journeys, target, theme::INK);
            self.painter.circle_filled(end, 5.0, theme::INK);
            let text = match (turns, journeys.is_uncertain(target)) {
                (0, false) => "This turn".to_owned(),
                (0, true) => "Maybe this turn".to_owned(),
                (n, false) => wording::turns(n),
                (n, true) => format!("Maybe {}", wording::turns(n)),
            };
            self.arrival(target, &text, theme::INK);
        }
    }

    fn flag(&self, hex: Hex) {
        let at = self.place.center_of(hex);
        let radius = self.place.radius * 0.3;
        self.painter
            .circle(at, radius, theme::PAPER, Stroke::new(2.0, theme::OWN));
        symbols::draw(self.painter, symbols::FLAG, at, radius * 0.6, theme::OWN);
    }

    fn arrival(&self, hex: Hex, text: &str, color: Color32) {
        self.plate(self.place.offset(hex, 0.0, -0.55), text, color);
    }

    fn route(&self, unit: &Unit, journeys: &Journeys, target: Hex, color: Color32) -> Pos2 {
        let mut from = self.place.center_of(unit.at);
        for hex in journeys.route(target) {
            let to = self.place.center_of(hex);
            let stroke = Stroke::new(3.0, color);
            if journeys.is_uncertain(hex) {
                self.dotted(&[from, to], 2.0, color);
            } else if journeys.turns(hex) == Some(0) {
                self.painter.line_segment([from, to], stroke);
            } else {
                self.painter
                    .extend(Shape::dashed_line(&[from, to], stroke, 6.0, 5.0));
            }
            from = to;
        }
        from
    }

    fn plate(&self, center: Pos2, text: &str, fill: Color32) -> Rect {
        let galley = self.painter.layout_no_wrap(
            text.to_owned(),
            theme::bold(self.label_size()),
            Color32::WHITE,
        );
        let rect = Rect::from_center_size(center, galley.size() + vec2(12.0, 4.0));
        self.painter.rect(
            rect,
            CornerRadius::same(2),
            fill,
            Stroke::new(1.0, theme::PAPER),
            StrokeKind::Outside,
        );
        self.painter
            .galley(rect.min + vec2(6.0, 2.0), galley, Color32::WHITE);
        rect
    }

    fn yields(&self, hex: Hex) {
        let Some(seen) = self.map().tiles.get(&hex) else {
            return;
        };
        let groups: Vec<_> = yield_groups(seen.tile.yields).collect();
        let size = self.yield_size();
        let step = size * 1.55;
        let start = -step * (groups.len() as f32 - 1.0) / 2.0;
        for (index, (resource, count)) in groups.into_iter().enumerate() {
            let middle =
                self.place.offset(hex, 0.0, FEATURE_ROW) + vec2(start + step * index as f32, 0.0);
            self.painter.text(
                middle,
                Align2::RIGHT_CENTER,
                count,
                theme::bold(size),
                theme::INK,
            );
            symbols::draw(
                self.painter,
                symbols::of_resource(resource),
                middle + vec2(size * 0.42, 0.0),
                size * 0.36,
                theme::INK,
            );
        }
    }

    fn citizens(&self, city: &CityView) {
        let observation = &self.scene.view.observation;
        for tile in observation.claimable(city) {
            for side in 0..SIDES {
                self.painter.extend(Shape::dashed_line(
                    &self.edge(tile, side, 0.84),
                    Stroke::new(1.5, theme::OWN),
                    4.0,
                    4.0,
                ));
            }
        }
        let stays = |tile: Hex| {
            let moved = self.scene.citizen.as_ref();
            moved.is_none_or(|citizen| citizen.from != tile)
        };
        let radius = self.place.radius * 0.24;
        for &tile in &city.worked_tiles {
            if stays(tile) {
                self.token(tile, symbols::CITIZEN, theme::PAPER, theme::OWN);
            }
            if city.locked_tiles.contains(&tile) {
                let at = self.place.offset(tile, 0.0, MIDDLE_ROW);
                self.painter
                    .circle_stroke(at, radius * 1.75, Stroke::new(2.0, theme::MARKED));
            }
        }
        if let Some(citizen) = &self.scene.citizen {
            self.token(citizen.from, symbols::LEAVES, theme::OWN, Color32::WHITE);
            self.token(citizen.to, symbols::COMES, theme::OWN, Color32::WHITE);
        }
    }

    fn token(&self, tile: Hex, symbol: Symbol, fill: Color32, ink: Color32) {
        let at = self.place.offset(tile, 0.0, MIDDLE_ROW);
        let radius = self.place.radius * 0.24;
        self.painter
            .circle(at, radius * 1.35, fill, Stroke::new(1.5, theme::OWN));
        symbols::draw(self.painter, symbol, at, radius * 0.8, ink);
    }

    fn cities(&self) {
        for banner in banners::all(self.scene.view) {
            let at = banner.at;
            let color = match banner.facts {
                Facts::Own(_) => theme::OWN,
                Facts::Foreign { .. } => theme::FOREIGN,
            };
            symbols::draw(
                self.painter,
                symbols::CITY,
                self.place.offset(at, 0.0, CITY_ROW),
                self.place.radius * 0.3,
                color,
            );
            match &banner.facts {
                Facts::Own(details) => self.banner(at, &banner.name, details),
                Facts::Foreign { owner } => self.foreign_banner(at, &banner.name, owner),
            }
        }
    }

    fn written(&self, text: &str, font: FontId, color: Color32) -> Arc<Galley> {
        self.painter.layout_no_wrap(text.to_owned(), font, color)
    }

    fn banner_size(&self) -> f32 {
        (self.place.radius * 0.36).clamp(SMALLEST_LABEL, LARGEST_BANNER)
    }

    fn clears_units_below(&self, city: Hex, bottom: f32) -> bool {
        bottom <= self.row_below(city, UNIT_ROW - UNIT_SIZE)
    }

    fn clears_yields_below(&self, city: Hex, bottom: f32) -> bool {
        let yields = self.row_below(city, FEATURE_ROW) - self.yield_size() * 0.6;
        !self.shows_yields() || bottom <= yields
    }

    fn row_below(&self, city: Hex, row: f32) -> f32 {
        self.place.offset(city, 0.0, ROW_BELOW + row).y
    }

    fn foreign_banner(&self, at: Hex, name: &str, owner: &str) {
        let middle = self.place.offset(at, 0.0, PLATE_ROW);
        let plate = self.plate(middle, name, theme::FOREIGN);
        let owner = self.written(
            owner,
            FontId::proportional(self.banner_size()),
            theme::FOREIGN,
        );
        let top = plate.bottom() + 1.0;
        let bottom = top + owner.size().y + 2.0;
        if self.clears_units_below(at, bottom) && self.clears_yields_below(at, bottom) {
            self.line_below(pos2(middle.x, top), owner, None, theme::FOREIGN);
        }
    }

    fn banner(&self, at: Hex, name: &str, details: &Details) {
        let size = self.banner_size();
        let bold = |text: &str, color| self.written(text, theme::bold(size), color);
        let citizens = bold(&details.citizens, theme::OWN);
        let name = bold(name, Color32::WHITE);
        let growth = bold(&details.growth, Color32::WHITE);
        let line = name.size().y;
        let middle = self.place.offset(at, 0.0, PLATE_ROW);
        let height = line + 2.0 + GROWTH_BAR;
        let work_top = middle.y + height / 2.0 + 1.0;
        let work_bottom = work_top + line + 2.0;
        let shows_growth = self.clears_units_below(at, work_bottom);
        let shows_work = shows_growth && self.clears_yields_below(at, work_bottom);

        let chip = citizens.size().x + 2.0 * BANNER_PADDING;
        let symbol = size * 0.72;
        let growth_width = BANNER_PADDING + symbol + 1.0 + growth.size().x;
        let growth_width = if shows_growth { growth_width } else { 0.0 };
        let width = chip + name.size().x + 2.0 * BANNER_PADDING + growth_width;
        let plate = Rect::from_center_size(middle, vec2(width, height));
        let corners = CornerRadius::same(2);
        let edge = Stroke::new(1.0, theme::PAPER);
        self.painter
            .rect(plate, corners, theme::OWN, edge, StrokeKind::Outside);
        let bar = plate.with_min_y(plate.bottom() - GROWTH_BAR);
        let chip = plate.with_max_x(plate.left() + chip).with_max_y(bar.top());
        self.painter.rect_filled(chip, corners, theme::PAPER);
        let top = plate.top() + 1.0;
        let left = plate.left() + BANNER_PADDING;
        self.painter.galley(pos2(left, top), citizens, theme::OWN);
        let left = chip.right() + BANNER_PADDING;
        let name_end = left + name.size().x;
        self.painter.galley(pos2(left, top), name, Color32::WHITE);
        if !shows_growth {
            return;
        }
        let left = name_end + BANNER_PADDING;
        let center = pos2(left + symbol / 2.0, top + line / 2.0);
        symbols::draw(
            self.painter,
            symbols::FOOD,
            center,
            symbol / 2.0,
            Color32::WHITE,
        );
        self.painter
            .galley(pos2(left + symbol + 1.0, top), growth, Color32::WHITE);
        self.painter
            .rect_filled(bar, CornerRadius::ZERO, theme::OWN_PRESSED);
        let grown = bar.with_max_x(bar.left() + bar.width() * details.grown);
        self.painter
            .rect_filled(grown, CornerRadius::ZERO, theme::MARKED);
        if shows_work {
            self.work(pos2(middle.x, work_top), size, &details.work);
        }
    }

    fn work(&self, top: Pos2, size: f32, work: &Work) {
        let (name, turns, ink) = match work {
            Work::Nothing => ("Nothing queued", None, theme::WARNING),
            Work::Underway { name, turns } => (name.as_str(), turns.as_ref(), theme::INK),
        };
        let font = match work {
            Work::Nothing => theme::bold(size),
            Work::Underway { .. } => FontId::proportional(size),
        };
        let name = self.written(name, font, ink);
        let turns = turns.map(|turns| self.written(turns, theme::bold(size), ink));
        self.line_below(top, name, turns, theme::OWN);
    }

    fn line_below(&self, top: Pos2, text: Arc<Galley>, figure: Option<Arc<Galley>>, edge: Color32) {
        let gap = self.banner_size() * 0.4;
        let extra = figure.as_ref().map_or(0.0, |figure| gap + figure.size().x);
        let inner = vec2(text.size().x + extra, text.size().y);
        let plate = Rect::from_min_size(
            pos2(top.x - inner.x / 2.0 - BANNER_PADDING, top.y),
            inner + vec2(2.0 * BANNER_PADDING, 2.0),
        );
        self.painter.rect(
            plate,
            CornerRadius::same(2),
            theme::PAPER,
            Stroke::new(1.0, edge),
            StrokeKind::Inside,
        );
        let start = plate.min + vec2(BANNER_PADDING, 1.0);
        let end = start + vec2(text.size().x + gap, 0.0);
        self.painter.galley(start, text, theme::INK);
        if let Some(figure) = figure {
            self.painter.galley(end, figure, theme::INK);
        }
    }

    fn units(&self) {
        let spot = |hex: Hex, kind: UnitKind| {
            let column = if kind.same_slot(UnitKind::Settler) {
                UNIT_COLUMN
            } else {
                -UNIT_COLUMN
            };
            let row = if self.has_city(hex) || self.is_beside_a_city(hex) {
                GARRISON_ROW
            } else {
                UNIT_ROW
            };
            self.place.offset(hex, column, row)
        };
        let radius = self.place.radius * UNIT_SIZE;
        for unit in &self.map().units {
            let at = spot(unit.at, unit.kind);
            let ready = unit.movement > 0
                && !self.scene.skipped.contains(&unit.id)
                && !self.scene.view.standing.contains_key(&unit.id);
            let (fill, glyph) = if ready {
                (theme::OWN, Color32::WHITE)
            } else {
                (theme::PAPER, theme::OWN)
            };
            let edge = if ready { Color32::WHITE } else { theme::OWN };
            self.painter
                .circle(at, radius, fill, Stroke::new(1.5, edge));
            symbols::draw(
                self.painter,
                symbols::of_unit(unit.kind),
                at,
                radius * 0.58,
                glyph,
            );
            if self
                .scene
                .unit
                .is_some_and(|selected| selected.id == unit.id)
            {
                self.painter
                    .circle_stroke(at, radius + 3.0, Stroke::new(3.0, theme::MARKED));
            }
        }
        for unit in &self.map().contacts {
            let at = spot(unit.at, unit.kind);
            let reach = radius * 1.3;
            let corners = [
                vec2(0.0, -reach),
                vec2(reach, 0.0),
                vec2(0.0, reach),
                vec2(-reach, 0.0),
            ];
            self.painter.add(Shape::convex_polygon(
                corners.map(|corner| at + corner).to_vec(),
                theme::FOREIGN,
                Stroke::new(1.5, Color32::WHITE),
            ));
            symbols::draw(
                self.painter,
                symbols::of_unit(unit.kind),
                at,
                radius * 0.52,
                Color32::WHITE,
            );
        }
    }

    fn prices(&self, city: &CityView) {
        let price = wording::amount(city.purchase_cost);
        for tile in self.scene.view.observation.claimable(city) {
            let at = self.place.offset(tile, 0.0, MIDDLE_ROW);
            let size = self.label_size();
            let text = self.painter.text(
                at - vec2(size * 0.35, 0.0),
                Align2::CENTER_CENTER,
                &price,
                FontId::proportional(size),
                theme::OWN,
            );
            symbols::draw(
                self.painter,
                symbols::GOLD,
                text.right_center() + vec2(size * 0.45, 0.0),
                size * 0.34,
                theme::OWN,
            );
        }
    }
}
