use eframe::egui::{Pos2, Rect, Vec2, pos2, vec2};
use sim::{Hex, MapSize};

const WIDTH: f32 = 1.732_050_8;
const ROW_STEP: f32 = 1.5;
const USUAL: f32 = 36.0;
const SMALLEST: f32 = 18.0;
const LARGEST: f32 = 80.0;
const COMFORTABLE_MARGIN: f32 = 2.0;
const HEXES_PAST_THE_EDGE: f32 = 2.0;

pub(crate) const SIDES: usize = 6;

#[derive(Clone, Copy, Debug)]
pub struct Camera {
    center: Vec2,
    radius: Option<f32>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Sheet {
    pub(crate) area: Rect,
    pub(crate) size: MapSize,
}

#[derive(Clone, Copy, Debug)]
pub struct Projection {
    pub area: Rect,
    pub radius: f32,
    pub(crate) land: Rect,
    center: Vec2,
}

pub(crate) fn plane(hex: Hex) -> Vec2 {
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

pub(crate) fn nearest(column: i32, row: i32, size: MapSize) -> Hex {
    let within = |at: i32, count: u16| at.clamp(0, i32::from(count) - 1) as u16;
    Hex {
        column: within(column, size.columns.get()),
        row: within(row, size.rows.get()),
    }
}

impl Sheet {
    fn land(&self) -> Rect {
        let last = plane(Hex {
            column: self.size.columns.get() - 1,
            row: self.size.rows.get() - 1,
        });
        let shifted = if self.size.rows.get() > 1 { 1.0 } else { 0.5 };
        let right = WIDTH * (f32::from(self.size.columns.get() - 1) + shifted);
        Rect::from_min_max(pos2(-WIDTH / 2.0, -1.0), pos2(right, last.y + 1.0))
    }

    pub(crate) fn miniature_size(&self) -> Vec2 {
        let land = self.land().size();
        land * (self.area.size() / land).min_elem()
    }

    pub(crate) fn miniature(&self) -> Projection {
        let land = self.land();
        Projection {
            area: self.area,
            radius: self.area.width() / land.width(),
            land: self.area,
            center: land.center().to_vec2(),
        }
    }

    fn room(&self) -> Rect {
        let past = vec2(WIDTH, ROW_STEP) * HEXES_PAST_THE_EDGE;
        self.land().expand2(past)
    }

    fn radius_filling(&self, land: Rect) -> f32 {
        (self.area.size() / land.size()).max_elem()
    }

    fn smallest(&self) -> f32 {
        self.radius_filling(self.room()).max(SMALLEST)
    }

    fn limited(&self, radius: f32) -> f32 {
        let smallest = self.smallest();
        radius.clamp(smallest, smallest.max(LARGEST))
    }

    fn opening(&self) -> f32 {
        self.limited(self.radius_filling(self.land()).max(USUAL))
    }

    fn kept_within(&self, land: Rect, center: Vec2, radius: f32) -> Vec2 {
        let half = self.area.size() / 2.0 / radius;
        let along = |center: f32, low: f32, high: f32| {
            if low < high {
                center.clamp(low, high)
            } else {
                (low + high) / 2.0
            }
        };
        vec2(
            along(center.x, land.left() + half.x, land.right() - half.x),
            along(center.y, land.top() + half.y, land.bottom() - half.y),
        )
    }
}

impl Camera {
    pub(crate) fn at(hex: Hex) -> Self {
        Self {
            center: plane(hex),
            radius: None,
        }
    }

    pub(crate) fn project(&self, sheet: &Sheet) -> Projection {
        let (radius, within) = match self.radius {
            Some(radius) => (sheet.limited(radius), sheet.room()),
            None => (sheet.opening(), sheet.land()),
        };
        let center = sheet.kept_within(within, self.center, radius);
        let on_screen = |at: Pos2| sheet.area.center() + (at.to_vec2() - center) * radius;
        let land = sheet.land();
        Projection {
            area: sheet.area,
            radius,
            land: Rect::from_min_max(on_screen(land.min), on_screen(land.max)),
            center,
        }
    }

    fn settle(&mut self, sheet: &Sheet, land: Rect, center: Vec2, radius: f32) {
        self.center = sheet.kept_within(land, center, radius);
        self.radius = Some(radius);
    }

    pub(crate) fn pan(&mut self, points: Vec2, sheet: &Sheet) {
        let Projection { center, radius, .. } = self.project(sheet);
        self.settle(sheet, sheet.room(), center - points / radius, radius);
    }

    pub(crate) fn zoom(&mut self, factor: f32, fixed: Pos2, sheet: &Sheet) {
        let before = self.project(sheet);
        let offset = fixed - sheet.area.center();
        let anchor = before.center + offset / before.radius;
        let radius = sheet.limited(before.radius * factor);
        self.settle(sheet, sheet.room(), anchor - offset / radius, radius);
    }

    pub(crate) fn look_at(&mut self, hex: Hex, sheet: &Sheet) {
        let radius = self.project(sheet).radius;
        self.settle(sheet, sheet.land(), plane(hex), radius);
    }

    pub(crate) fn reveal(&mut self, hex: Hex, sheet: &Sheet) {
        let place = self.project(sheet);
        if !place.comfortable().contains(place.center_of(hex)) {
            self.look_at(hex, sheet);
        }
    }

    pub(crate) fn follow(&mut self, hex: Hex, sheet: &Sheet) {
        let place = self.project(sheet);
        let at = place.center_of(hex);
        self.pan(place.comfortable().clamp(at) - at, sheet);
    }
}

impl Projection {
    fn comfortable(&self) -> Rect {
        self.area.shrink(self.radius * COMFORTABLE_MARGIN)
    }

    pub(crate) fn width(&self) -> f32 {
        WIDTH * self.radius
    }

    pub fn center_of(&self, hex: Hex) -> Pos2 {
        self.area.center() + (plane(hex) - self.center) * self.radius
    }

    pub(crate) fn bounds_of(&self, hex: Hex) -> Rect {
        Rect::from_points(&self.corners(hex))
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

    pub(crate) fn frame_of(&self, view: &Projection) -> Rect {
        let center = self.area.center() + (view.center - self.center) * self.radius;
        Rect::from_center_size(center, view.area.size() * (self.radius / view.radius))
    }

    pub fn hex_at(&self, at: Pos2, size: MapSize) -> Option<Hex> {
        let (column, row) = self.position_at(at);
        let hex = Hex {
            column: u16::try_from(column).ok()?,
            row: u16::try_from(row).ok()?,
        };
        size.contains(hex).then_some(hex)
    }

    pub(crate) fn nearest_hex(&self, at: Pos2, size: MapSize) -> Hex {
        let (column, row) = self.position_at(at);
        nearest(column, row, size)
    }

    fn position_at(&self, at: Pos2) -> (i32, i32) {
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
        (column + row.div_euclid(2), row)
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
