mod nature;
mod stage;
mod works;

use std::array::from_fn;
use std::collections::BTreeMap;
use std::sync::Arc;

use eframe::egui::epaint::{Mesh, Vertex};
use eframe::egui::{Color32, Painter, Pos2, Shape, Stroke, Vec2};
use sim::{Climate, Feature, Hex, Improvement, RoadCondition, Terrain, TileDefinition};

use super::Atlas;
use super::edges::{Lanes, Line, RIM, STEPS, contour, grain, rim, side_line};
use super::pen::Pen;
use crate::camera::{Projection, SIDES, neighbor, plane};
use crate::claims::Owner;
use crate::desk::View;
use crate::theme;
use stage::Stage;

const OWN_TINT: f32 = 0.12;
const FOREIGN_TINT: f32 = 0.09;
const GRID: f32 = 0.22;
const OVERLAP: f32 = 1.01;
const SWATCH_BLEED: f32 = 0.92;
const WATER_LINES: [(f32, f32); 3] = [(0.13, 0.62), (0.25, 0.42), (0.38, 0.26)];
const REDRAWN_AFTER: f32 = 0.05;
const KEPT_APART: f32 = 0.01;
const HALFWAY: f32 = 0.55;
const AT_CORNERS: f32 = 0.45;
const AT_EDGES: f32 = 0.15;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Land {
    pub(crate) terrain: Terrain,
    pub(crate) climate: Climate,
    pub(crate) feature: Option<Feature>,
}

impl Land {
    pub(crate) fn of(tile: &TileDefinition) -> Self {
        Self {
            terrain: tile.terrain,
            climate: tile.climate,
            feature: tile.feature,
        }
    }

    fn is_water(self) -> bool {
        self.terrain == Terrain::Coast
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Road {
    condition: RoadCondition,
    is_visible: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Beyond {
    Edge,
    Unexplored,
    Known(Land),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct River {
    is_visible: bool,
    is_drawn_here: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Side {
    beyond: Beyond,
    river: Option<River>,
    road: Option<Road>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Town {
    citizens: u32,
    is_own: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tint {
    None,
    Own,
    Foreign,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Plot {
    hex: Hex,
    land: Land,
    sides: [Side; SIDES],
    road: Option<Road>,
    improvement: Option<Improvement>,
    town: Option<Town>,
    tint: Tint,
    is_visible: bool,
    is_quiet: bool,
}

const FOREIGN_TOWN: u32 = 6;

impl Plot {
    fn of(atlas: &Atlas, hex: Hex) -> Option<Self> {
        let map = atlas.map();
        let seen = map.tiles.get(&hex)?;
        let is_visible = map.visible.contains(&hex);
        let road = |at: Hex| {
            Some(Road {
                condition: map.tiles.get(&at)?.tile.road?,
                is_visible: map.visible.contains(&at),
            })
        };
        let sides = from_fn(|side| {
            let Some(next) = neighbor(hex, side, map.size) else {
                return Side {
                    beyond: Beyond::Edge,
                    river: None,
                    road: None,
                };
            };
            let known = map.tiles.get(&next);
            let banks = [hex.min(next), hex.max(next)];
            Side {
                beyond: known.map_or(Beyond::Unexplored, |seen| {
                    Beyond::Known(Land::of(&seen.tile))
                }),
                river: map.rivers.contains(&banks).then(|| River {
                    is_visible: is_visible || map.visible.contains(&next),
                    is_drawn_here: known.is_none() || hex < next,
                }),
                road: road(next),
            }
        });
        let mut own = atlas.scene.view.observation.cities.iter();
        let own = own.find(|city| city.at == hex).map(|city| Town {
            citizens: city.population,
            is_own: true,
        });
        let foreign = seen.foreign_city.as_ref().map(|_| Town {
            citizens: FOREIGN_TOWN,
            is_own: false,
        });
        Some(Self {
            hex,
            land: Land::of(&seen.tile),
            sides,
            road: road(hex),
            improvement: seen.tile.improvement,
            town: own.or(foreign),
            tint: match atlas.claims.owner(hex) {
                Owner::Nobody => Tint::None,
                Owner::Player => Tint::Own,
                Owner::Rival(_) => Tint::Foreign,
            },
            is_visible,
            is_quiet: atlas.shows_yields(),
        })
    }

    fn alone(land: Land, improvement: Option<Improvement>) -> Self {
        let side = Side {
            beyond: Beyond::Known(land),
            river: None,
            road: None,
        };
        Self {
            hex: Hex { column: 3, row: 2 },
            land,
            sides: [side; SIDES],
            road: None,
            improvement,
            town: None,
            tint: Tint::None,
            is_visible: true,
            is_quiet: false,
        }
    }

    fn finished(&self, color: Color32) -> Color32 {
        let color = if self.is_visible {
            color
        } else {
            theme::remembered(color)
        };
        match self.tint {
            Tint::None => color,
            Tint::Own => color.lerp_to_gamma(theme::OWN, OWN_TINT),
            Tint::Foreign => color.lerp_to_gamma(theme::FOREIGN_LAND, FOREIGN_TINT),
        }
    }

    fn ground(&self) -> Color32 {
        self.finished(theme::land(self.land))
    }

    fn known(&self, side: usize) -> Option<Land> {
        match self.sides[side].beyond {
            Beyond::Known(land) => Some(land),
            Beyond::Edge | Beyond::Unexplored => None,
        }
    }

    fn shores(&self) -> [bool; SIDES] {
        from_fn(|side| {
            let beyond = self.known(side);
            self.land.is_water() && beyond.is_some_and(|land| !land.is_water())
        })
    }

    fn lanes(&self) -> Lanes {
        let roads = self.sides.map(|side| side.road.is_some());
        Lanes::new(self.hex, &roads, self.town.is_some())
    }

    fn river_lines(&self) -> impl Iterator<Item = Line> {
        let sides = (0..SIDES).filter(|&side| self.sides[side].river.is_some());
        sides.map(|side| side_line(self.hex, side))
    }

    fn road_lines(&self) -> Vec<Vec<Vec2>> {
        if self.road.is_none() {
            return Vec::new();
        }
        let lanes = self.lanes();
        let sides = (0..SIDES).filter(|&side| self.sides[side].road.is_some());
        sides.map(|side| lanes.toward(side)).collect()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Layer {
    Ground,
    WaterLines,
    Grid,
    Shore,
    Banks,
    Rivers,
    Fields,
    RoadEdges,
    Roads,
    Pictures(i32),
}

type Drawing = fn(&Plot, &mut Pen);

struct Piece {
    layer: Layer,
    mesh: Mesh,
}

struct Drawn {
    plot: Option<Plot>,
    checked: u64,
    pieces: Vec<Piece>,
}

#[derive(Default)]
pub(crate) struct Landscape {
    drawn: BTreeMap<Hex, Drawn>,
    radius: f32,
    pixels_per_point: f32,
    shown: Option<(Arc<View>, bool)>,
    edition: u64,
}

impl Landscape {
    pub(super) fn paint(&mut self, atlas: &Atlas, view: &Arc<View>, hexes: &[Hex]) {
        let place = &atlas.place;
        let pixels_per_point = atlas.painter.ctx().pixels_per_point();
        let is_near = (place.radius / self.radius).ln().abs() <= REDRAWN_AFTER;
        let is_as_close = (self.radius >= super::GLYPHS_FROM) == atlas.shows_glyphs();
        if !is_near || !is_as_close || pixels_per_point != self.pixels_per_point {
            self.drawn.clear();
            self.radius = place.radius;
            self.pixels_per_point = pixels_per_point;
        }
        let is_quiet = atlas.shows_yields();
        let is_shown = |(shown, was_quiet): &(Arc<View>, bool)| {
            Arc::ptr_eq(shown, view) && *was_quiet == is_quiet
        };
        if !self.shown.as_ref().is_some_and(is_shown) {
            self.shown = Some((view.clone(), is_quiet));
            self.edition += 1;
        }
        for &hex in hexes {
            self.refresh(atlas, hex);
        }
        let whole = self.assembled(place, hexes);
        let mut painter = atlas.painter.clone();
        painter.set_clip_rect(place.area.expand(KEPT_APART));
        painter.add(Shape::mesh(whole));
    }

    fn refresh(&mut self, atlas: &Atlas, hex: Hex) {
        let drawn = self.drawn.get_mut(&hex);
        if drawn
            .as_ref()
            .is_some_and(|drawn| drawn.checked == self.edition)
        {
            return;
        }
        let plot = Plot::of(atlas, hex);
        if let Some(drawn) = drawn
            && drawn.plot == plot
        {
            drawn.checked = self.edition;
            return;
        }
        let mut pen = Pen::new(self.radius, self.pixels_per_point);
        let pieces = match &plot {
            Some(plot) => draw(plot, &mut pen).collect(),
            None => vec![grid(&mut pen)],
        };
        let checked = self.edition;
        self.drawn.insert(
            hex,
            Drawn {
                plot,
                checked,
                pieces,
            },
        );
    }

    fn assembled(&self, place: &Projection, hexes: &[Hex]) -> Mesh {
        let scale = place.radius / self.radius;
        let pieces = hexes.iter().flat_map(|&hex| {
            let center = place.center_of(hex);
            let pieces = self.drawn[&hex].pieces.iter();
            pieces.map(move |piece| (center, piece))
        });
        let mut pieces: Vec<_> = pieces.collect();
        pieces.sort_by_key(|(_, piece)| piece.layer);
        joined(&pieces, scale)
    }
}

pub(crate) fn swatch(
    painter: &Painter,
    center: Pos2,
    radius: f32,
    land: Land,
    improvement: Option<Improvement>,
) {
    let mut pen = Pen::new(radius, painter.ctx().pixels_per_point());
    let plot = Plot::alone(land, improvement);
    let pieces: Vec<_> = draw(&plot, &mut pen).collect();
    let pieces: Vec<_> = pieces.iter().map(|piece| (center, piece)).collect();
    painter.add(Shape::mesh(joined(&pieces, SWATCH_BLEED)));
}

fn joined(pieces: &[(Pos2, &Piece)], scale: f32) -> Mesh {
    let mut whole = Mesh::default();
    let count = |of: fn(&Mesh) -> usize| pieces.iter().map(|(_, piece)| of(&piece.mesh)).sum();
    whole.vertices.reserve(count(|mesh| mesh.vertices.len()));
    whole.indices.reserve(count(|mesh| mesh.indices.len()));
    for (center, Piece { mesh, .. }) in pieces {
        let first = whole.vertices.len() as u32;
        let indices = mesh.indices.iter().map(|index| index + first);
        whole.indices.extend(indices);
        let vertices = mesh.vertices.iter().map(|vertex| Vertex {
            pos: *center + vertex.pos.to_vec2() * scale,
            ..*vertex
        });
        whole.vertices.extend(vertices);
    }
    whole
}

fn grid(pen: &mut Pen) -> Piece {
    let corners: [Vec2; 4] =
        from_fn(|corner| Vec2::angled((60.0 * corner as f32 - 30.0).to_radians()));
    pen.trace(&corners, pen.fine(theme::SEPIA.gamma_multiply(GRID)));
    Piece {
        layer: Layer::Grid,
        mesh: pen.finished(),
    }
}

fn draw<'a>(plot: &'a Plot, pen: &'a mut Pen) -> impl Iterator<Item = Piece> + use<'a> {
    let flat: [(Layer, Drawing); 7] = [
        (Layer::Ground, ground),
        (Layer::WaterLines, water_lines),
        (Layer::Shore, shore),
        (Layer::Banks, |plot, pen| rivers(plot, pen, true)),
        (Layer::Rivers, |plot, pen| rivers(plot, pen, false)),
        (Layer::RoadEdges, |plot, pen| roads(plot, pen, true)),
        (Layer::Roads, |plot, pen| roads(plot, pen, false)),
    ];
    let mut pieces = vec![grid(pen)];
    for (layer, draw) in flat {
        draw(plot, pen);
        let mesh = pen.finished();
        pieces.push(Piece { layer, mesh });
    }
    let mut stage = Stage::new(plot, pen.is_close());
    nature::plan(&mut stage);
    works::plan(&mut stage);
    pieces.extend(stage.drawn(pen));
    pieces.into_iter().filter(|piece| !piece.mesh.is_empty())
}

fn ground(plot: &Plot, pen: &mut Pen) {
    let origin = plane(plot.hex);
    let around = plot.around();
    let color = |at: Vec2| {
        let spot = origin + at;
        let color = if plot.land.is_water() {
            let depth = around.depth(at) + grain(spot * 1.4) * 0.2;
            theme::SHALLOWS.lerp_to_gamma(theme::SEA, depth.clamp(0.0, 1.0))
        } else {
            let grain = grain(spot * 1.3) * 0.28;
            let end = if grain > 0.0 {
                Color32::WHITE
            } else {
                theme::INK
            };
            around
                .blended(at)
                .lerp_to_gamma(end, grain.max(-grain * 0.6))
        };
        plot.finished(color)
    };
    let rim = rim(plot.hex);
    let center = pen.vertex(Vec2::ZERO, color(Vec2::ZERO));
    let inner: [_; SIDES] = from_fn(|side| {
        let at = rim[side * STEPS] * HALFWAY;
        pen.vertex(at, color(at))
    });
    let outer = rim.map(|at| pen.vertex(at * OVERLAP, color(at)));
    for side in 0..SIDES {
        let next = (side + 1) % SIDES;
        let middle = side * STEPS + STEPS / 2;
        pen.triangle([center, inner[side], inner[next]]);
        pen.triangle([inner[side], outer[middle], inner[next]]);
        for step in side * STEPS..(side + 1) * STEPS {
            let nearest = if step < middle { side } else { next };
            pen.triangle([inner[nearest], outer[step], outer[(step + 1) % RIM]]);
        }
    }
}

struct Around {
    lands: Vec<(Vec2, bool, Color32)>,
}

impl Plot {
    fn around(&self) -> Around {
        let center = [(Vec2::ZERO, self.land)];
        let next = (0..SIDES).filter_map(|side| {
            let way = Vec2::angled((60.0 * side as f32).to_radians());
            Some((way * 3.0_f32.sqrt(), self.known(side)?))
        });
        let lands = center.into_iter().chain(next);
        Around {
            lands: lands
                .map(|(at, land)| (at, land.is_water(), theme::land(land)))
                .collect(),
        }
    }
}

impl Around {
    fn weights(&self, at: Vec2) -> impl Iterator<Item = (f32, bool, Color32)> {
        self.lands.iter().map(move |&(center, is_water, color)| {
            let near = 1.0 - (at - center).length_sq() / 2.25;
            (near.max(0.0).powi(4) + 1e-6, is_water, color)
        })
    }

    fn blended(&self, at: Vec2) -> Color32 {
        let mut sum = [0.0; 3];
        let mut total = 0.0;
        for (weight, _, color) in self.weights(at).filter(|(_, is_water, _)| !is_water) {
            for (sum, channel) in sum.iter_mut().zip([color.r(), color.g(), color.b()]) {
                *sum += f32::from(channel) * weight;
            }
            total += weight;
        }
        let [red, green, blue] = sum.map(|channel| (channel / total).round() as u8);
        Color32::from_rgb(red, green, blue)
    }

    fn depth(&self, at: Vec2) -> f32 {
        let (mut land, mut total) = (0.0, 0.0);
        for (weight, is_water, _) in self.weights(at) {
            total += weight;
            land += if is_water { 0.0 } else { weight };
        }
        1.0 - (land / total * 2.0).min(1.0)
    }
}

impl Plot {
    fn recalled(&self, color: Color32, is_visible: bool) -> Color32 {
        if is_visible {
            color
        } else {
            color.lerp_to_gamma(theme::WASHED_OUT, 0.55)
        }
    }
}

fn water_lines(plot: &Plot, pen: &mut Pen) {
    let shores = plot.shores();
    let lines = if pen.is_close() { 3 } else { 2 };
    for side in (0..SIDES).filter(|&side| shores[side]) {
        for (inset, strength) in WATER_LINES.into_iter().take(lines) {
            let color = theme::SEA.lerp_to_gamma(theme::SEPIA, strength);
            let line = contour(plot.hex, side, inset, &shores);
            pen.trace(&line, pen.fine(plot.recalled(color, plot.is_visible)));
        }
    }
}

fn shore(plot: &Plot, pen: &mut Pen) {
    let shores = plot.shores();
    let coast = plot.recalled(theme::SEPIA, plot.is_visible);
    let coast = Stroke::new(pen.width(0.055, 1.3), coast);
    for side in (0..SIDES).filter(|&side| shores[side]) {
        pen.trace_past_its_ends(&side_line(plot.hex, side), coast, AT_CORNERS);
    }
    let shade = theme::UNCHARTED.lerp_to_gamma(theme::SEPIA, 0.4);
    let shade = Stroke::new(pen.width(0.09, 1.0), shade);
    let end = Stroke::new(1.5, theme::SEPIA);
    let sides = (0..SIDES).filter(|&side| plot.sides[side].beyond == Beyond::Unexplored);
    for side in sides {
        let line = side_line(plot.hex, side);
        pen.trace(&line.map(|at| at * 1.05), shade);
        pen.trace_past_its_ends(&line, end, AT_CORNERS);
    }
}

fn rivers(plot: &Plot, pen: &mut Pen, is_edge: bool) {
    let whole = pen.width(0.14, 2.4);
    let (width, color) = if is_edge {
        (whole, theme::SEPIA)
    } else {
        (whole - pen.width(0.045, 1.4), theme::RIVER)
    };
    for side in 0..SIDES {
        let Some(river) = plot.sides[side].river.filter(|river| river.is_drawn_here) else {
            continue;
        };
        let color = plot.recalled(color, river.is_visible);
        let stroke = Stroke::new(width, color);
        pen.trace_past_its_ends(&side_line(plot.hex, side), stroke, AT_CORNERS);
    }
}

fn roads(plot: &Plot, pen: &mut Pen, is_edge: bool) {
    let Some(road) = plot.road else {
        return;
    };
    let whole = pen.width(0.15, 3.4);
    let (width, color) = if is_edge {
        (whole, theme::ROAD_EDGE)
    } else {
        (whole - 2.0 * pen.width(0.035, 0.9), theme::ROAD)
    };
    let color = plot.recalled(color, road.is_visible);
    let lines = plot.road_lines();
    if road.condition == RoadCondition::Damaged {
        if is_edge {
            for line in lines {
                pen.trace_dashed(&line, Stroke::new(width * 0.5, color), 0.14);
            }
        }
        return;
    }
    if lines.is_empty() && plot.town.is_some() {
        return;
    }
    let stroke = Stroke::new(width, color);
    if let [one, other] = &lines[..]
        && plot.town.is_none()
    {
        let back = other.iter().rev().skip(1);
        let through: Vec<_> = one.iter().chain(back).copied().collect();
        pen.trace_past_its_ends(&through, stroke, AT_EDGES);
        return;
    }
    pen.dot(plot.lanes().hub(), width / 2.0, color);
    for line in lines {
        pen.trace_past_its_ends(&line, stroke, AT_EDGES);
    }
}
