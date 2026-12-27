mod edges;
mod ground;
mod labels;
mod landscape;
mod motion;
mod pen;
mod roads;

use std::collections::BTreeSet;
use std::sync::Arc;

use eframe::egui::{
    Color32, CornerRadius, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2, pos2, vec2,
};
use sim::{ActorId, CityView, Hex, Journeys, MapView, Moves, Unit, UnitId, UnitKind};

use crate::app::Walk;
use crate::banners;
use crate::camera::{Projection, SIDES};
use crate::citizens::Move;
use crate::claims::Claims;
use crate::desk::View;
use crate::symbols::{self, Symbol};
use crate::{theme, wording};
pub(crate) use labels::yield_groups;
use labels::{Heading, Label, bounds};
pub(crate) use landscape::{Land, Landscape, swatch};
pub(crate) use motion::Motion;

const GLYPHS_FROM: f32 = 27.0;
const FIGURES_FROM: f32 = 35.0;

const FEATURE_ROW: f32 = -0.44;
const MIDDLE_ROW: f32 = 0.12;
const MIDDLE_ROW_AFAR: f32 = 0.3;
const GARRISON_ROW: f32 = -0.06;
const GARRISON_ROW_AFAR: f32 = -0.7;
const UNIT_ROW: f32 = 0.3;
const FOOT_ROW: f32 = 0.7;
const UNIT_COLUMN: f32 = 0.38;
const UNIT_SIZE: f32 = 0.3;
const SMALLEST_UNIT: f32 = 6.5;
const SMALLEST_TOKEN: f32 = 6.5;
const PLATE_REACH: u32 = 2;
const ROW_BELOW: f32 = 1.5;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Token {
    Governed,
    Placed,
    Leaves,
    Comes,
    Site,
}

pub(crate) struct Scene<'a> {
    pub(crate) view: &'a Arc<View>,
    pub(crate) motion: &'a Motion,
    pub(crate) cursor: Hex,
    pub(crate) hover: Option<Hex>,
    pub(crate) unit: Option<&'a Unit>,
    pub(crate) journeys: Option<&'a Journeys>,
    pub(crate) city: Option<&'a CityView>,
    pub(crate) citizen: Option<Move>,
    pub(crate) skipped: &'a BTreeSet<UnitId>,
    pub(crate) walk: Option<&'a Walk>,
    pub(crate) sites: &'a [Hex],
    pub(crate) show_yields: bool,
    pub(crate) show_connections: bool,
}

struct Atlas<'a> {
    painter: &'a Painter,
    place: Projection,
    scene: &'a Scene<'a>,
    claims: Claims<'a>,
}

pub(crate) fn paint(
    painter: &Painter,
    place: Projection,
    scene: &Scene,
    landscape: &mut Landscape,
    moving: &mut Vec<(UnitId, Pos2, f32)>,
) {
    moving.clear();
    let atlas = Atlas {
        painter,
        place,
        scene,
        claims: Claims::known_to(scene.view),
    };
    let headings = atlas.headings();
    let banners: Vec<_> = banners::all(scene.view, scene.show_connections).collect();
    let mut names = atlas.banners(&banners, &[]);
    let arrivals = atlas.arrivals(&headings, &bounds(&names));
    if !arrivals
        .iter()
        .all(|label| label.is_clear_of(&bounds(&names)))
    {
        names = atlas.banners(&banners, &bounds(&arrivals));
    }
    let plates = bounds(&names);
    let mut taken = [plates.clone(), bounds(&arrivals)].concat();
    taken.retain(|rect| rect.intersects(place.area));

    let shown: Vec<_> = place.hexes(atlas.map().size).collect();
    atlas.sheet();
    landscape.paint(&atlas, scene.view, &shown);
    atlas.borders(&shown);
    for &hex in &shown {
        atlas.find(hex);
    }
    if scene.show_connections {
        atlas.connections();
    }
    match scene.city {
        Some(city) => atlas.citizens(city, &plates),
        None => {
            atlas.reach();
            atlas.sites(&plates);
        }
    }
    for (at, progress) in scene.motion.marks() {
        let ink = theme::MARKED.gamma_multiply(1.0 - progress);
        atlas.outline(at, 0.62 + 0.3 * progress, Stroke::new(3.5, ink));
    }
    if atlas.shows_yields() {
        let mut taken = taken.clone();
        if scene.city.is_none() {
            if !atlas.shows_figures() {
                taken.extend(atlas.unit_marks(&plates));
            }
            for (key, kind) in scene.motion.travelers() {
                if let Some(at) = atlas.traveling(key, kind, &plates) {
                    let reach = atlas.unit_reach() * 1.3;
                    taken.push(Rect::from_center_size(at, Vec2::splat(2.0 * reach)));
                }
            }
        }
        atlas.write(shown.iter().filter_map(|&hex| atlas.yields(hex)), &taken);
    }
    atlas.outline(scene.cursor, 0.94, Stroke::new(2.0, theme::INK));
    if let Some(hover) = scene.hover {
        atlas.outline(hover, 0.9, Stroke::new(1.0, theme::INK));
    }
    if let Some(unit) = scene.unit {
        atlas.outline(unit.at, 0.86, Stroke::new(3.0, theme::MARKED));
        atlas.routes();
    }
    match scene.city {
        Some(city) if atlas.shows_glyphs() => {
            let land = scene.view.observation.claimable(city);
            let prices = land.into_iter().map(|tile| atlas.price(tile, city));
            atlas.write(prices, &taken);
        }
        Some(_) => {}
        None => atlas.units(&plates, moving),
    }
    atlas.write(names, &[]);
    atlas.write(arrivals, &[]);
}

fn diamond(center: Pos2, reach: f32) -> Vec<Pos2> {
    let corners = [(0.0, -reach), (reach, 0.0), (0.0, reach), (-reach, 0.0)];
    corners.map(|(x, y)| center + vec2(x, y)).to_vec()
}

impl<'a> Atlas<'a> {
    fn map(&self) -> &'a MapView {
        &self.scene.view.observation.map
    }

    fn shows_glyphs(&self) -> bool {
        self.place.radius >= GLYPHS_FROM
    }

    fn shows_figures(&self) -> bool {
        self.place.radius >= FIGURES_FROM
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

    fn write(&self, labels: impl IntoIterator<Item = Label>, taken: &[Rect]) {
        for label in labels {
            if label.is_clear_of(taken) {
                self.painter.extend(label.shapes);
            }
        }
    }

    fn outline(&self, hex: Hex, scale: f32, stroke: Stroke) {
        let corners = self.place.corners_scaled(hex, scale);
        self.painter
            .add(Shape::closed_line(corners.to_vec(), stroke));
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
                let mut outline = self.place.corners_scaled(hex, 0.84).to_vec();
                outline.push(outline[0]);
                self.dotted(&outline, 1.0, theme::OWN);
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
        let dots = Shape::dotted_line(path, color, radius * 4.0, radius);
        self.painter.extend(dots);
    }

    fn considered(&self) -> Option<(Hex, u32, bool)> {
        let (unit, journeys) = (self.scene.unit?, self.scene.journeys?);
        let target = self.scene.hover.unwrap_or(self.scene.cursor);
        let is_the_walk = self.scene.walk.is_some_and(|walk| walk.to == target);
        if is_the_walk || target == unit.at {
            return None;
        }
        Some((
            target,
            journeys.turns(target)?,
            journeys.is_uncertain(target),
        ))
    }

    fn headings(&self) -> Vec<Heading> {
        let considered = self.considered();
        let arrival = considered.map(|(at, turns, uncertain)| Heading {
            at,
            text: match (turns, uncertain) {
                (0, false) => "This turn".to_owned(),
                (0, true) => "Maybe this turn".to_owned(),
                (n, false) => wording::turns(n),
                (n, true) => format!("Maybe {}", wording::turns(n)),
            },
            color: theme::INK,
        });
        let walk = self.scene.walk.filter(|walk| {
            considered.is_none_or(|(target, ..)| target.distance(walk.to) > PLATE_REACH)
        });
        let walk = walk.map(|walk| Heading {
            at: walk.to,
            text: wording::turns_left(walk),
            color: theme::OWN,
        });
        arrival.into_iter().chain(walk).collect()
    }

    fn routes(&self) {
        let (Some(unit), Some(journeys)) = (self.scene.unit, self.scene.journeys) else {
            return;
        };
        if let Some(walk) = self.scene.walk {
            if let Some(ways) = &walk.ways {
                self.route(unit, ways, walk.to, theme::OWN);
            }
            self.flag(walk.to);
        }
        if let Some((target, ..)) = self.considered() {
            let end = self.route(unit, journeys, target, theme::INK);
            self.painter.circle_filled(end, 5.0, theme::INK);
        }
    }

    fn flag(&self, hex: Hex) {
        let at = self.place.center_of(hex);
        let radius = self.place.radius * 0.3;
        self.painter
            .circle(at, radius, theme::PAPER, Stroke::new(2.0, theme::OWN));
        symbols::draw(self.painter, symbols::FLAG, at, radius * 0.6, theme::OWN);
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

    fn citizens(&self, city: &CityView, plates: &[Rect]) {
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
        let moved = self.scene.citizen.as_ref();
        for &tile in &city.worked_tiles {
            if moved.is_none_or(|citizen| citizen.from != tile) {
                let token = if city.locked_tiles.contains(&tile) {
                    Token::Placed
                } else {
                    Token::Governed
                };
                self.token(tile, token, plates);
            }
        }
        if let Some(citizen) = moved {
            self.token(citizen.from, Token::Leaves, plates);
            self.token(citizen.to, Token::Comes, plates);
        }
    }

    fn sites(&self, plates: &[Rect]) {
        for &site in self.scene.sites {
            if let Some(column) = self.column_beside_units(site) {
                self.token_in(site, column, Token::Site, plates);
            }
        }
    }

    fn column_beside_units(&self, hex: Hex) -> Option<f32> {
        let own = self.map().units.iter().map(|unit| (unit.at, unit.kind));
        let foreign = self.map().contacts.iter().map(|unit| (unit.at, unit.kind));
        let here = own.chain(foreign).filter(|&(at, _)| at == hex);
        let (civilians, soldiers): (Vec<_>, Vec<_>) =
            here.partition(|(_, kind)| kind.same_slot(UnitKind::Settler));
        match (civilians.is_empty(), soldiers.is_empty()) {
            (true, true) => Some(0.0),
            (false, true) => Some(-UNIT_COLUMN),
            (true, false) => Some(UNIT_COLUMN),
            (false, false) => None,
        }
    }

    fn token(&self, tile: Hex, token: Token, plates: &[Rect]) {
        self.token_in(tile, 0.0, token, plates);
    }

    fn token_in(&self, tile: Hex, column: f32, token: Token, plates: &[Rect]) {
        let (symbol, fill, ink): (Symbol, _, _) = match token {
            Token::Governed => (symbols::CITIZEN, theme::PAPER, theme::OWN),
            Token::Placed => (symbols::CITIZEN, theme::MARKED, theme::INK),
            Token::Leaves => (symbols::LEAVES, theme::OWN, Color32::WHITE),
            Token::Comes => (symbols::COMES, theme::OWN, Color32::WHITE),
            Token::Site => (symbols::CITY, theme::PAPER, theme::OWN),
        };
        let row = if self.shows_glyphs() {
            MIDDLE_ROW
        } else {
            MIDDLE_ROW_AFAR
        };
        let reach = (self.place.radius * 0.324).max(SMALLEST_TOKEN);
        let at = self.beside_plates(self.place.offset(tile, column, row), reach, plates);
        let edge = Stroke::new(1.5, theme::OWN);
        if token == Token::Placed {
            let square = Rect::from_center_size(at, Vec2::splat(reach * 1.8));
            let corners = CornerRadius::same(2);
            self.painter
                .rect(square, corners, fill, edge, StrokeKind::Middle);
        } else {
            self.painter.circle(at, reach, fill, edge);
        }
        symbols::draw(self.painter, symbol, at, reach * 0.6, ink);
    }

    fn beside_plates(&self, at: Pos2, reach: f32, plates: &[Rect]) -> Pos2 {
        let token = Rect::from_center_size(at, Vec2::splat(2.0 * reach));
        let Some(plate) = plates.iter().find(|plate| plate.intersects(token)) else {
            return at;
        };
        let furthest = self.place.width() / 2.0 - reach - 1.0;
        let x = if at.x < plate.center().x {
            (plate.left() - reach - 1.0).max(at.x - furthest)
        } else {
            (plate.right() + reach + 1.0).min(at.x + furthest)
        };
        pos2(x, at.y)
    }

    fn unit_spot(&self, hex: Hex, kind: UnitKind, reach: f32, plates: &[Rect]) -> Pos2 {
        let column = if kind.same_slot(UnitKind::Settler) {
            UNIT_COLUMN
        } else {
            -UNIT_COLUMN
        };
        let usual = self.place.offset(hex, column, UNIT_ROW);
        let mark = Rect::from_center_size(usual, Vec2::splat(2.0 * reach));
        let is_covered = plates.iter().any(|plate| plate.intersects(mark));
        if !is_covered && !self.has_city(hex) {
            return usual;
        }
        let row = if self.shows_glyphs() {
            GARRISON_ROW
        } else {
            GARRISON_ROW_AFAR
        };
        self.place.offset(hex, column, row)
    }

    fn unit_reach(&self) -> f32 {
        (self.place.radius * UNIT_SIZE).max(SMALLEST_UNIT)
    }

    fn unit_marks(&self, plates: &[Rect]) -> impl Iterator<Item = Rect> {
        let reach = self.unit_reach();
        let own = self.map().units.iter().map(|unit| (unit.at, unit.kind));
        let foreign = self.map().contacts.iter().map(|unit| (unit.at, unit.kind));
        own.chain(foreign).map(move |(at, kind)| {
            let spot = self.unit_spot(at, kind, reach, plates);
            Rect::from_center_size(spot, Vec2::splat(2.0 * reach))
        })
    }

    fn traveling(&self, key: (ActorId, UnitId), kind: UnitKind, plates: &[Rect]) -> Option<Pos2> {
        let step = self.scene.motion.step(key)?;
        let map = self.map();
        let visible = &map.visible;
        if key.0 != map.actor && !(visible.contains(&step.from) && visible.contains(&step.to)) {
            return None;
        }
        let spot = |at| self.unit_spot(at, kind, self.unit_reach(), plates);
        Some(spot(step.from).lerp(spot(step.to), step.fraction))
    }

    fn units(&self, plates: &[Rect], moving: &mut Vec<(UnitId, Pos2, f32)>) {
        let radius = self.unit_reach();
        let map = self.map();
        for unit in &map.contacts {
            let key = (unit.owner, unit.id);
            if self.traveling(key, unit.kind, plates).is_none() {
                let at = self.unit_spot(unit.at, unit.kind, radius, plates);
                self.foreign(unit.kind, at);
            }
        }
        for (key, kind) in self.scene.motion.travelers() {
            if key.0 != map.actor
                && let Some(at) = self.traveling(key, kind, plates)
            {
                self.foreign(kind, at);
            }
        }
        let selected = self.scene.unit.map(|unit| unit.id);
        let others = map.units.iter().filter(|unit| selected != Some(unit.id));
        for unit in others.chain(self.scene.unit) {
            let at = if let Some(at) = self.traveling((map.actor, unit.id), unit.kind, plates) {
                moving.push((unit.id, at, radius));
                at
            } else {
                self.unit_spot(unit.at, unit.kind, radius, plates)
            };
            let ready = unit.movement > Moves::ZERO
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
            if selected == Some(unit.id) {
                self.painter
                    .circle_stroke(at, radius + 3.0, Stroke::new(3.0, theme::MARKED));
            }
        }
    }

    fn foreign(&self, kind: UnitKind, at: Pos2) {
        let radius = self.unit_reach();
        self.painter.add(Shape::convex_polygon(
            diamond(at, radius * 1.3),
            theme::FOREIGN,
            Stroke::new(1.5, Color32::WHITE),
        ));
        symbols::draw(
            self.painter,
            symbols::of_unit(kind),
            at,
            radius * 0.52,
            Color32::WHITE,
        );
    }
}
