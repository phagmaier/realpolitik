use std::collections::BTreeSet;
use std::f32::consts::TAU;

use eframe::egui::{Color32, Pos2, Shape, Stroke, StrokeKind, Vec2};
use sim::Hex;

use super::{Atlas, FOOT_ROW};
use crate::camera::{SIDES, neighbor};
use crate::claims::Owner;
use crate::{symbols, theme};

const FOG: f32 = 0.6;
const BORDER: f32 = 0.95;
const BAND: f32 = 0.74;
const MARGIN: f32 = 0.6;
const STUDS_FROM: f32 = 24.0;
const COMPASS_FIRST: [u16; 2] = [6, 7];
const COMPASS_APART: [usize; 2] = [22, 19];
const COMPASS_LINES: usize = 16;

pub(super) fn faded(color: Color32) -> Color32 {
    color.lerp_to_gamma(theme::WASHED_OUT, FOG)
}

impl Atlas<'_> {
    pub(super) fn sheet(&self) {
        let sheet = self.place.land.expand(self.place.radius * MARGIN);
        self.painter
            .rect_filled(self.place.area, 0.0, theme::SURROUND);
        self.painter.rect_filled(sheet, 0.0, theme::PAPER);
        self.painter
            .rect_filled(self.place.land, 0.0, theme::UNCHARTED);
        self.compasses();
        for (outward, width) in [(0.0, 1.0), (4.0, 2.0)] {
            let line = Stroke::new(width, theme::SOFT_INK);
            self.painter
                .rect_stroke(sheet.expand(outward), 0.0, line, StrokeKind::Outside);
        }
    }

    fn compasses(&self) {
        let far = self.place.land.size().length();
        let on_land = self.place.area.intersect(self.place.land);
        let painter = self.painter.with_clip_rect(on_land);
        let dark = |share| theme::UNCHARTED.lerp_to_gamma(theme::SEPIA, share);
        let pale = |share| theme::UNCHARTED.lerp_to_gamma(theme::PAPER, share);
        let [line, faint] = [dark(0.28), pale(0.22)].map(|color| Stroke::new(1.0, color));
        let radius = self.place.radius;
        let size = self.map().size;
        let [columns, rows] = [size.columns.get(), size.rows.get()];
        let columns = (COMPASS_FIRST[0]..columns).step_by(COMPASS_APART[0]);
        let rows = (COMPASS_FIRST[1]..rows).step_by(COMPASS_APART[1]);
        let hexes = columns.flat_map(|column| rows.clone().map(move |row| Hex { column, row }));
        for center in hexes.map(|hex| self.place.center_of(hex)) {
            let toward = |step: usize, of: usize| Vec2::angled(TAU * step as f32 / of as f32);
            for step in 0..COMPASS_LINES {
                let stroke = if step % 2 == 0 { line } else { faint };
                let end = center + toward(step, COMPASS_LINES) * far;
                painter.line_segment([center, end], stroke);
            }
            for reach in [1.4, 1.6] {
                painter.circle_stroke(center, reach * radius, line);
            }
            for step in 0..16 {
                let point = step / 2;
                let long = if point % 2 == 0 { 1.35 } else { 0.85 };
                let tip = center + toward(point, 8) * long * radius;
                let beside = 2 * point + 15 + 2 * (step % 2);
                let hip = center + toward(beside, 16) * 0.32 * radius;
                let color = if step % 2 == 0 {
                    dark(0.45)
                } else {
                    pale(0.45)
                };
                painter.add(Shape::convex_polygon(
                    vec![center, tip, hip],
                    color,
                    Stroke::NONE,
                ));
            }
        }
    }

    pub(super) fn find(&self, hex: Hex) {
        let Some(seen) = self.map().tiles.get(&hex) else {
            return;
        };
        if !self.shows_glyphs() {
            return;
        }
        let tile = &seen.tile;
        let book = &self.scene.view.book;
        let waiting = (theme::PAPER, theme::INK);
        let resource = tile.resource.filter(|_| !self.has_city(hex));
        let (symbol, (fill, ink)) = if let Some(resource) = resource {
            let is_connected = tile.improvement.is_some_and(|by| book.connects(by, tile));
            let colors = if is_connected {
                (theme::INK, theme::PAPER)
            } else {
                waiting
            };
            (symbols::of_resource(book, resource), colors)
        } else if tile.wonder.is_some() {
            (symbols::NATURAL_WONDER, waiting)
        } else if tile.ruins {
            (symbols::RUINS, waiting)
        } else {
            return;
        };
        let visible = self.map().visible.contains(&hex);
        let shade = |color: Color32| if visible { color } else { faded(color) };
        let at = self.place.offset(hex, 0.0, FOOT_ROW);
        let radius = self.place.radius * 0.18;
        let edge = Stroke::new((radius * 0.2).max(1.0), shade(theme::INK));
        self.painter.circle(at, radius * 1.35, shade(fill), edge);
        symbols::draw(self.painter, symbol, at, radius, shade(ink));
    }

    pub(super) fn edge(&self, hex: Hex, side: usize, scale: f32) -> [Pos2; 2] {
        let corners = self.place.corners_scaled(hex, scale);
        [corners[side], corners[(side + 1) % SIDES]]
    }

    pub(super) fn borders(&self, shown: &[Hex]) {
        let owned: Vec<_> = shown
            .iter()
            .map(|&hex| (hex, self.claims.owner(hex)))
            .filter(|&(_, owner)| owner != Owner::Nobody)
            .collect();
        for &(hex, owner) in &owned {
            for side in self.claims.outer_sides(hex, owner) {
                self.band(hex, side, owner);
            }
            if owner != Owner::Player {
                self.stud(hex, owner);
            }
        }
        for &(hex, owner) in &owned {
            for side in self.claims.outer_sides(hex, owner) {
                self.border(hex, side, owner);
            }
        }
    }

    fn band(&self, hex: Hex, side: usize, owner: Owner) {
        let color = if owner == Owner::Player {
            theme::OWN
        } else {
            theme::FOREIGN
        };
        let [from, to] = self.edge(hex, side, BORDER);
        let [inner_from, inner_to] = self.edge(hex, side, BAND);
        self.painter.add(Shape::convex_polygon(
            vec![from, to, inner_to, inner_from],
            color.gamma_multiply(0.2),
            Stroke::NONE,
        ));
    }

    fn border(&self, hex: Hex, side: usize, owner: Owner) {
        let width = (self.place.radius * 0.09).max(2.0);
        let edge = self.edge(hex, side, BORDER);
        if owner == Owner::Player {
            self.painter
                .line_segment(edge, Stroke::new(width, theme::OWN));
        } else {
            self.painter.extend(Shape::dashed_line(
                &edge,
                Stroke::new(width, theme::FOREIGN),
                self.place.radius * 0.22,
                self.place.radius * 0.14,
            ));
        }
    }

    fn stud(&self, hex: Hex, owner: Owner) {
        let above: BTreeSet<_> = [4, 5]
            .into_iter()
            .filter_map(|side| neighbor(hex, side, self.map().size))
            .filter(|&at| self.claims.owner(at) == owner)
            .collect();
        if above.len() < 2 || self.has_city(hex) || self.place.radius < STUDS_FROM {
            return;
        }
        let at = self.place.offset(hex, 0.0, -1.0);
        self.painter.add(Shape::convex_polygon(
            super::diamond(at, self.place.radius * 0.08),
            theme::FOREIGN.gamma_multiply(0.75),
            Stroke::NONE,
        ));
    }
}
