use eframe::egui::{Color32, Painter, Pos2, Shape, Stroke, vec2};
use sim::{Improvement, Resource, ResourceKind, Rulebook, Terrain, UnitKind, Yield};

type Point = [f32; 2];

pub(crate) enum Mark {
    Line(&'static [Point]),
    Fill(&'static [Point]),
    Disc(Point, f32),
    Ring(Point, f32),
}

use Mark::{Disc, Fill, Line, Ring};

pub(crate) type Symbol = &'static [Mark];

pub(crate) const FOOD: Symbol = &[
    Line(&[[0.0, 1.0], [0.0, -0.4]]),
    Fill(&[[0.0, -1.0], [0.24, -0.68], [0.0, -0.32], [-0.24, -0.68]]),
    Fill(&[[0.06, -0.08], [0.2, -0.5], [0.64, -0.66], [0.5, -0.22]]),
    Fill(&[[-0.06, -0.08], [-0.5, -0.22], [-0.64, -0.66], [-0.2, -0.5]]),
    Fill(&[[0.06, 0.46], [0.2, 0.04], [0.64, -0.12], [0.5, 0.32]]),
    Fill(&[[-0.06, 0.46], [-0.5, 0.32], [-0.64, -0.12], [-0.2, 0.04]]),
];
pub(crate) const PRODUCTION: Symbol = &[
    Fill(&[
        [-0.8, -0.85],
        [0.5, -0.85],
        [0.85, -0.55],
        [0.5, -0.25],
        [-0.8, -0.25],
    ]),
    Fill(&[[-0.2, -0.25], [0.14, -0.25], [0.14, 1.0], [-0.2, 1.0]]),
];
pub(crate) const GOLD: Symbol = &[Ring([0.0, 0.0], 0.84), Disc([0.0, 0.0], 0.42)];
pub(crate) const SCIENCE: Symbol = &[
    Disc([0.0, -0.78], 0.22),
    Line(&[[-0.62, 0.95], [0.0, -0.7], [0.62, 0.95]]),
    Line(&[[-0.5, 0.2], [0.0, 0.42], [0.5, 0.2]]),
];
pub(crate) const CULTURE: Symbol = &[
    Fill(&[[-0.85, -0.95], [0.85, -0.95], [0.65, -0.58], [-0.65, -0.58]]),
    Fill(&[[-0.85, 0.68], [0.85, 0.68], [0.85, 0.95], [-0.85, 0.95]]),
    Line(&[[-0.42, -0.6], [-0.42, 0.7]]),
    Line(&[[0.0, -0.6], [0.0, 0.7]]),
    Line(&[[0.42, -0.6], [0.42, 0.7]]),
];
const SCOUT: Symbol = &[
    Fill(&[[0.0, -1.0], [0.42, 0.0], [-0.42, 0.0]]),
    Line(&[[0.42, 0.0], [0.0, 1.0], [-0.42, 0.0]]),
];
const WARRIOR: Symbol = &[
    Fill(&[
        [-0.8, -0.7],
        [0.3, -0.7],
        [0.3, 0.12],
        [-0.25, 0.9],
        [-0.8, 0.12],
    ]),
    Line(&[[0.68, 1.0], [0.68, -0.6]]),
    Fill(&[[0.68, -1.1], [0.92, -0.5], [0.44, -0.5]]),
];
const SWORDSMAN: Symbol = &[
    Fill(&[
        [0.0, -1.1],
        [0.2, -0.8],
        [0.2, 0.3],
        [-0.2, 0.3],
        [-0.2, -0.8],
    ]),
    Fill(&[[-0.6, 0.3], [0.6, 0.3], [0.6, 0.54], [-0.6, 0.54]]),
    Fill(&[[-0.12, 0.54], [0.12, 0.54], [0.12, 1.0], [-0.12, 1.0]]),
];
const SETTLER: Symbol = &[
    Fill(&[[-0.9, -0.12], [-0.7, -0.8], [0.7, -0.8], [0.9, -0.12]]),
    Fill(&[[-0.95, 0.0], [0.95, 0.0], [0.8, 0.32], [-0.8, 0.32]]),
    Ring([-0.48, 0.62], 0.27),
    Ring([0.48, 0.62], 0.27),
];
const WORKER: Symbol = &[
    Line(&[[-0.34, -0.95], [0.34, -0.95]]),
    Line(&[[0.0, -0.95], [0.0, 0.2]]),
    Fill(&[
        [-0.45, 0.05],
        [0.45, 0.05],
        [0.4, 0.55],
        [0.0, 1.0],
        [-0.4, 0.55],
    ]),
];
pub(crate) const CITY: Symbol = &[
    Fill(&[
        [-0.3, 0.7],
        [-0.3, -0.5],
        [0.0, -0.95],
        [0.3, -0.5],
        [0.3, 0.7],
    ]),
    Fill(&[
        [-0.98, 0.7],
        [-0.98, 0.05],
        [-0.68, -0.3],
        [-0.38, 0.05],
        [-0.38, 0.7],
    ]),
    Fill(&[
        [0.38, 0.7],
        [0.38, 0.05],
        [0.68, -0.3],
        [0.98, 0.05],
        [0.98, 0.7],
    ]),
];
pub(crate) const CITIZEN: Symbol = &[
    Disc([0.0, -0.5], 0.4),
    Fill(&[[-0.65, 0.9], [-0.45, 0.1], [0.45, 0.1], [0.65, 0.9]]),
];
pub(crate) const COMES: Symbol = &[
    Fill(&[[-1.0, -0.26], [1.0, -0.26], [1.0, 0.26], [-1.0, 0.26]]),
    Fill(&[[-0.26, -1.0], [0.26, -1.0], [0.26, 1.0], [-0.26, 1.0]]),
];
pub(crate) const LEAVES: Symbol = &[Fill(&[
    [-1.0, -0.26],
    [1.0, -0.26],
    [1.0, 0.26],
    [-1.0, 0.26],
])];
pub(crate) const DONE: Symbol = &[Line(&[[-0.75, 0.05], [-0.2, 0.6], [0.8, -0.6]])];
pub(crate) const FLAG: Symbol = &[
    Line(&[[-0.5, -1.0], [-0.5, 1.0]]),
    Fill(&[[-0.5, -1.0], [0.8, -0.5], [-0.5, 0.0]]),
];
const PLAIN: Symbol = &[
    Line(&[[-0.8, -0.3], [-0.55, 0.3]]),
    Line(&[[-0.5, -0.5], [-0.5, 0.3]]),
    Line(&[[-0.2, -0.3], [-0.45, 0.3]]),
    Line(&[[0.2, 0.0], [0.45, 0.6]]),
    Line(&[[0.5, -0.2], [0.5, 0.6]]),
    Line(&[[0.8, 0.0], [0.55, 0.6]]),
];
const HILL: Symbol = &[
    Line(&[
        [-1.0, 0.55],
        [-0.72, 0.0],
        [-0.35, -0.3],
        [0.02, 0.0],
        [0.25, 0.5],
    ]),
    Line(&[[0.05, 0.0], [0.4, -0.2], [0.75, 0.05], [1.0, 0.55]]),
    Line(&[[-0.2, 0.1], [-0.05, 0.5]]),
    Line(&[[0.6, 0.15], [0.72, 0.5]]),
];
const WOODLAND: Symbol = &[
    Fill(&[[-0.6, -0.55], [-0.22, 0.3], [-0.98, 0.3]]),
    Line(&[[-0.6, 0.3], [-0.6, 0.6]]),
    Fill(&[[0.02, -0.9], [0.44, 0.1], [-0.4, 0.1]]),
    Line(&[[0.02, 0.1], [0.02, 0.45]]),
    Fill(&[[0.62, -0.5], [1.0, 0.35], [0.24, 0.35]]),
    Line(&[[0.62, 0.35], [0.62, 0.65]]),
];
const MOUNTAIN: Symbol = &[
    Line(&[[-1.0, 0.7], [-0.35, -0.75], [0.12, 0.25]]),
    Fill(&[[-0.35, -0.75], [0.12, 0.25], [-0.05, 0.7], [-0.3, 0.0]]),
    Line(&[[0.0, 0.0], [0.42, -0.5], [1.0, 0.7]]),
    Fill(&[[0.42, -0.5], [1.0, 0.7], [0.62, 0.7], [0.4, 0.1]]),
];
const COAST: Symbol = &[
    Line(&[
        [-0.9, -0.3],
        [-0.6, -0.5],
        [-0.3, -0.3],
        [0.0, -0.5],
        [0.3, -0.3],
    ]),
    Line(&[
        [-0.3, 0.1],
        [0.0, -0.1],
        [0.3, 0.1],
        [0.6, -0.1],
        [0.9, 0.1],
    ]),
    Line(&[
        [-0.8, 0.5],
        [-0.5, 0.3],
        [-0.2, 0.5],
        [0.1, 0.3],
        [0.4, 0.5],
    ]),
];
const FARM: Symbol = &[
    Line(&[[-0.9, 0.7], [-0.45, -0.7]]),
    Line(&[[-0.3, 0.7], [0.0, -0.7]]),
    Line(&[[0.3, 0.7], [0.45, -0.7]]),
    Line(&[[0.9, 0.7], [0.9, -0.7]]),
];
const MINE: Symbol = &[
    Line(&[[-0.9, -0.1], [-0.45, -0.65], [0.15, -0.75], [0.8, -0.35]]),
    Line(&[[0.0, -0.7], [0.0, 0.95]]),
];
const OTHER_IMPROVEMENT: Symbol = &[
    Fill(&[[-0.95, -0.1], [0.0, -0.85], [0.95, -0.1]]),
    Line(&[[-0.62, -0.1], [-0.62, 0.8], [0.62, 0.8], [0.62, -0.1]]),
];
pub(crate) const BONUS: Symbol = &[
    Fill(&[[-0.95, 0.0], [0.95, 0.0], [0.62, 0.85], [-0.62, 0.85]]),
    Line(&[
        [-0.7, 0.0],
        [-0.55, -0.6],
        [0.0, -0.88],
        [0.55, -0.6],
        [0.7, 0.0],
    ]),
];
pub(crate) const LUXURY: Symbol = &[
    Fill(&[[-0.6, -0.8], [0.6, -0.8], [0.98, -0.3], [-0.98, -0.3]]),
    Fill(&[[-0.98, -0.1], [-0.38, -0.1], [-0.1, 0.8]]),
    Fill(&[[-0.2, -0.1], [0.2, -0.1], [0.0, 0.85]]),
    Fill(&[[0.38, -0.1], [0.98, -0.1], [0.1, 0.8]]),
];
const IRON: Symbol = &[
    Fill(&[[-1.0, -0.6], [1.0, -0.6], [0.45, -0.05], [-0.45, -0.05]]),
    Fill(&[[-0.28, -0.05], [0.28, -0.05], [0.28, 0.45], [-0.28, 0.45]]),
    Fill(&[[-0.7, 0.45], [0.7, 0.45], [0.7, 0.8], [-0.7, 0.8]]),
];
const HORSES: Symbol = &[
    Line(&[
        [-0.5, 0.9],
        [-0.8, 0.1],
        [-0.55, -0.6],
        [0.0, -0.85],
        [0.55, -0.6],
        [0.8, 0.1],
        [0.5, 0.9],
    ]),
    Line(&[[-0.85, 0.9], [-0.25, 0.9]]),
    Line(&[[0.25, 0.9], [0.85, 0.9]]),
];
const COAL: Symbol = &[
    Disc([0.0, -0.42], 0.44),
    Disc([-0.5, 0.42], 0.44),
    Disc([0.5, 0.42], 0.44),
];
const SALTPETER: Symbol = &[
    Line(&[[0.0, -0.95], [0.0, 0.95]]),
    Line(&[[-0.82, -0.48], [0.82, 0.48]]),
    Line(&[[-0.82, 0.48], [0.82, -0.48]]),
];
const OIL: Symbol = &[
    Fill(&[[0.0, -1.0], [0.5, 0.05], [-0.5, 0.05]]),
    Disc([0.0, 0.35], 0.58),
];
const URANIUM: Symbol = &[
    Disc([0.0, 0.0], 0.24),
    Fill(&[[-0.2, -0.36], [0.2, -0.36], [0.5, -0.88], [-0.5, -0.88]]),
    Fill(&[[0.42, 0.0], [0.2, 0.36], [0.5, 0.88], [1.0, 0.0]]),
    Fill(&[[-0.42, 0.0], [-0.2, 0.36], [-0.5, 0.88], [-1.0, 0.0]]),
];
const OTHER_STRATEGIC: Symbol = &[Fill(&[[0.0, -0.9], [0.8, 0.0], [0.0, 0.9], [-0.8, 0.0]])];
pub(crate) const NATURAL_WONDER: Symbol = &[
    Fill(&[[-0.3, -0.85], [0.3, 0.7], [-0.95, 0.7]]),
    Fill(&[[0.45, -0.3], [0.98, 0.7], [0.4, 0.7]]),
    Line(&[[-0.95, 0.92], [0.98, 0.92]]),
];
pub(crate) const RUINS: Symbol = &[
    Fill(&[[-0.95, 0.65], [0.95, 0.65], [0.95, 0.92], [-0.95, 0.92]]),
    Fill(&[[-0.78, -0.85], [-0.42, -0.65], [-0.42, 0.65], [-0.78, 0.65]]),
    Fill(&[[-0.18, 0.05], [0.18, -0.15], [0.18, 0.65], [-0.18, 0.65]]),
    Fill(&[[0.42, -0.45], [0.78, -0.25], [0.78, 0.65], [0.42, 0.65]]),
];

pub(crate) fn of_unit(kind: UnitKind) -> Symbol {
    match kind {
        UnitKind::Scout => SCOUT,
        UnitKind::Warrior => WARRIOR,
        UnitKind::Swordsman => SWORDSMAN,
        UnitKind::Settler => SETTLER,
        UnitKind::Worker => WORKER,
    }
}

pub(crate) fn of_terrain(terrain: Terrain) -> Symbol {
    match terrain {
        Terrain::Plain => PLAIN,
        Terrain::Hill => HILL,
        Terrain::Woodland => WOODLAND,
        Terrain::Mountain => MOUNTAIN,
        Terrain::Coast => COAST,
    }
}

pub(crate) fn of_improvement(improvement: Improvement) -> Symbol {
    match improvement.id() {
        "farm" => FARM,
        "mine" => MINE,
        _ => OTHER_IMPROVEMENT,
    }
}

pub(crate) fn of_resource(book: &Rulebook, resource: Resource) -> Symbol {
    match (book.resource_kind(resource), resource.id()) {
        (Some(ResourceKind::Bonus), _) => BONUS,
        (Some(ResourceKind::Luxury), _) => LUXURY,
        (_, "iron") => IRON,
        (_, "horses") => HORSES,
        (_, "coal") => COAL,
        (_, "saltpeter") => SALTPETER,
        (_, "oil") => OIL,
        (_, "uranium") => URANIUM,
        _ => OTHER_STRATEGIC,
    }
}

pub(crate) fn of_yield(kind: Yield) -> Symbol {
    match kind {
        Yield::Food => FOOD,
        Yield::Production => PRODUCTION,
        Yield::Gold => GOLD,
        Yield::Science => SCIENCE,
        Yield::Culture => CULTURE,
    }
}

pub(crate) const LINKED: Symbol = &[Ring([-0.42, 0.0], 0.5), Ring([0.42, 0.0], 0.5)];
pub(crate) const BROKEN: Symbol = &[
    Line(&[[-0.75, -0.75], [0.75, 0.75]]),
    Line(&[[0.75, -0.75], [-0.75, 0.75]]),
];
pub(crate) const CLOSED: Symbol = &[Fill(&[
    [-0.95, -0.3],
    [0.95, -0.3],
    [0.95, 0.3],
    [-0.95, 0.3],
])];

const BOLD: f32 = 0.2;
const FINE: f32 = 0.11;

pub(crate) fn draw(painter: &Painter, symbol: Symbol, center: Pos2, radius: f32, color: Color32) {
    painter.extend(bold(symbol, center, radius, color));
}

pub(crate) fn sketch(painter: &Painter, symbol: Symbol, center: Pos2, radius: f32, color: Color32) {
    painter.extend(shapes(symbol, center, radius, color, FINE));
}

pub(crate) fn bold(
    symbol: Symbol,
    center: Pos2,
    radius: f32,
    color: Color32,
) -> impl Iterator<Item = Shape> {
    shapes(symbol, center, radius, color, BOLD)
}

fn shapes(
    symbol: Symbol,
    center: Pos2,
    radius: f32,
    color: Color32,
    weight: f32,
) -> impl Iterator<Item = Shape> {
    let place = move |[x, y]: Point| center + vec2(x, y) * radius;
    let stroke = Stroke::new((radius * weight).max(1.0), color);
    symbol.iter().map(move |mark| match *mark {
        Line(points) => Shape::line(points.iter().copied().map(place).collect(), stroke),
        Fill(points) => Shape::convex_polygon(
            points.iter().copied().map(place).collect(),
            color,
            Stroke::NONE,
        ),
        Disc(at, size) => Shape::circle_filled(place(at), size * radius, color),
        Ring(at, size) => Shape::circle_stroke(place(at), size * radius, stroke),
    })
}
