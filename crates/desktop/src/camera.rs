use eframe::egui::{Pos2, Rect, Vec2, pos2, vec2};
use sim::{Hex, MapSize};

const WIDTH: f32 = 1.732_050_8;
const ROW_STEP: f32 = 1.5;
const SMALLEST: f32 = 18.0;
const LARGEST: f32 = 80.0;
const COMFORTABLE_MARGIN: f32 = 2.0;

pub(crate) const SIDES: usize = 6;
pub(crate) const EAST: usize = 0;
pub(crate) const WEST: usize = 3;

#[derive(Clone, Copy, Debug)]
pub struct Camera {
    center: Vec2,
    radius: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Projection {
    pub area: Rect,
    pub radius: f32,
    center: Vec2,
}

fn plane(hex: Hex) -> Vec2 {
    let shift = if hex.row % 2 == 1 { 0.5 } else { 0.0 };
    vec2(
        WIDTH * (f32::from(hex.column) + shift),
        ROW_STEP * f32::from(hex.row),
    )
}

pub(crate) fn neighbor(hex: Hex, side: usize, size: MapSize) -> Option<Hex> {
    let shift = i32::from(hex.row % 2);
    let (columns, rows) = [
        (1, 0),
        (shift, 1),
        (shift - 1, 1),
        (-1, 0),
        (shift - 1, -1),
        (shift, -1),
    ][side];
    let hex = Hex {
        column: u16::try_from(i32::from(hex.column) + columns).ok()?,
        row: u16::try_from(i32::from(hex.row) + rows).ok()?,
    };
    size.contains(hex).then_some(hex)
}

impl Camera {
    pub fn at(hex: Hex) -> Self {
        Self {
            center: plane(hex),
            radius: 36.0,
        }
    }

    pub fn project(&self, area: Rect) -> Projection {
        Projection {
            area,
            radius: self.radius,
            center: self.center,
        }
    }

    pub(crate) fn pan(&mut self, points: Vec2, size: MapSize) {
        self.center -= points / self.radius;
        let far = plane(Hex {
            column: size.columns.get() - 1,
            row: size.rows.get() - 1,
        });
        self.center = self.center.clamp(Vec2::ZERO, far);
    }

    pub(crate) fn zoom(&mut self, factor: f32, fixed: Pos2, area: Rect) {
        let offset = fixed - area.center();
        let anchor = self.center + offset / self.radius;
        self.radius = (self.radius * factor).clamp(SMALLEST, LARGEST);
        self.center = anchor - offset / self.radius;
    }

    pub(crate) fn look_at(&mut self, hex: Hex) {
        self.center = plane(hex);
    }

    pub(crate) fn reveal(&mut self, hex: Hex, area: Rect) {
        let margin = self.radius * COMFORTABLE_MARGIN;
        if !area
            .shrink(margin)
            .contains(self.project(area).center_of(hex))
        {
            self.look_at(hex);
        }
    }

    pub(crate) fn follow(&mut self, hex: Hex, area: Rect) {
        let comfortable = area.shrink(self.radius * COMFORTABLE_MARGIN);
        let at = self.project(area).center_of(hex);
        self.center += (at - comfortable.clamp(at)) / self.radius;
    }
}

impl Projection {
    pub fn center_of(&self, hex: Hex) -> Pos2 {
        self.area.center() + (plane(hex) - self.center) * self.radius
    }

    pub fn corners(&self, hex: Hex) -> [Pos2; SIDES] {
        self.corners_scaled(hex, 1.0)
    }

    pub(crate) fn corners_scaled(&self, hex: Hex, scale: f32) -> [Pos2; SIDES] {
        let center = self.center_of(hex);
        std::array::from_fn(|corner| {
            let angle = (60.0 * corner as f32 - 30.0).to_radians();
            center + Vec2::angled(angle) * self.radius * scale
        })
    }

    pub fn hex_at(&self, at: Pos2, size: MapSize) -> Option<Hex> {
        let from_origin = (at - self.area.center()) / self.radius + self.center;
        let r = from_origin.y / ROW_STEP;
        let q = from_origin.x / WIDTH - r / 2.0;
        let s = -q - r;
        let (mut column, mut row, diagonal) = (q.round(), r.round(), s.round());
        let (dq, dr, ds) = ((column - q).abs(), (row - r).abs(), (diagonal - s).abs());
        if dq > dr && dq > ds {
            column = -row - diagonal;
        } else if dr > ds {
            row = -column - diagonal;
        }
        let (column, row) = (column as i32, row as i32);
        let hex = Hex {
            column: u16::try_from(column + row.div_euclid(2)).ok()?,
            row: u16::try_from(row).ok()?,
        };
        size.contains(hex).then_some(hex)
    }

    pub(crate) fn hexes(&self, size: MapSize) -> impl Iterator<Item = Hex> + use<> {
        let span = |low: f32, high: f32, step: f32, count: u16| {
            let first = (low / step).floor().max(0.0) as u16;
            let last = (high / step).ceil().clamp(0.0, f32::from(count - 1)) as u16;
            first..=last
        };
        let reach = self.area.size() / 2.0 / self.radius + Vec2::splat(1.0);
        let low = self.center - reach;
        let high = self.center + reach;
        let columns = span(low.x - WIDTH, high.x, WIDTH, size.columns.get());
        span(low.y, high.y, ROW_STEP, size.rows.get())
            .flat_map(move |row| columns.clone().map(move |column| Hex { column, row }))
    }

    pub(crate) fn offset(&self, hex: Hex, x: f32, y: f32) -> Pos2 {
        let center = self.center_of(hex);
        pos2(center.x + x * self.radius, center.y + y * self.radius)
    }
}
