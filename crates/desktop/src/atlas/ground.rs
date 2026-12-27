use std::collections::BTreeSet;

use eframe::egui::{Color32, Pos2, Shape, Stroke, StrokeKind, Vec2};
use sim::{ActorId, Hex, Terrain};

use super::{Atlas, FEATURE_ROW, FOOT_ROW};
use crate::camera::{SIDES, neighbor};
use crate::{symbols, theme};

const FOG: f32 = 0.6;
const OWN_TINT: f32 = 0.13;
const FOREIGN_TINT: f32 = 0.08;
const BORDER: f32 = 0.95;
const BAND: f32 = 0.74;
const MARGIN: f32 = 0.6;
const STUDS_FROM: f32 = 24.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Owner {
    Nobody,
    Player,
    Rival(ActorId),
}

pub(super) fn faded(color: Color32) -> Color32 {
    color.lerp_to_gamma(theme::WASHED_OUT, FOG)
}

fn scatter(hex: Hex, salt: u32) -> f32 {
    let mut mixed = u32::from(hex.column).wrapping_mul(0x9e37_79b1)
        ^ u32::from(hex.row).wrapping_mul(0x85eb_ca77)
        ^ salt.wrapping_mul(0xc2b2_ae3d);
    mixed = (mixed ^ (mixed >> 15)).wrapping_mul(0x2c1b_3c6d);
    mixed = (mixed ^ (mixed >> 12)).wrapping_mul(0x297a_2d39);
    (mixed >> 16) as f32 / 65_536.0
}

impl Atlas<'_> {
    pub(super) fn sheet(&self) {
        let sheet = self.place.land.expand(self.place.radius * MARGIN);
        self.painter
            .rect_filled(self.place.area, 0.0, theme::SURROUND);
        self.painter.rect_filled(sheet, 0.0, theme::PAPER);
        for (outward, width) in [(0.0, 1.0), (4.0, 2.0)] {
            let line = Stroke::new(width, theme::SOFT_INK);
            self.painter
                .rect_stroke(sheet.expand(outward), 0.0, line, StrokeKind::Outside);
        }
    }

    fn owner(&self, hex: Hex) -> Owner {
        let seen = self.map().tiles.get(&hex);
        match seen.and_then(|seen| seen.foreign_owner) {
            _ if self.own_land.contains(&hex) => Owner::Player,
            Some(rival) => Owner::Rival(rival),
            None => Owner::Nobody,
        }
    }

    pub(super) fn land(&self, hex: Hex) {
        let Some(seen) = self.map().tiles.get(&hex) else {
            self.unexplored(hex);
            return;
        };
        let grid = Stroke::new(1.0, theme::RULE.gamma_multiply(0.7));
        let corners = self.place.corners(hex).to_vec();
        let visible = self.map().visible.contains(&hex);
        let plain = theme::land(seen.tile.terrain);
        let land = if visible { plain } else { faded(plain) };
        let fill = match self.owner(hex) {
            Owner::Nobody => land,
            Owner::Player => land.lerp_to_gamma(theme::OWN, OWN_TINT),
            Owner::Rival(_) => land.lerp_to_gamma(theme::FOREIGN_LAND, FOREIGN_TINT),
        };
        self.painter.add(Shape::convex_polygon(corners, fill, grid));
        if !visible {
            self.hatch(hex);
        }
        let ink = fill.lerp_to_gamma(theme::INK, if visible { 0.55 } else { 0.3 });
        self.terrain(hex, seen.tile.terrain, ink);
    }

    fn unexplored(&self, hex: Hex) {
        let grid = Stroke::new(1.0, theme::PAPER.gamma_multiply(0.25));
        let corners = self.place.corners(hex).to_vec();
        self.painter
            .add(Shape::convex_polygon(corners, theme::UNCHARTED, grid));
        let ink = theme::PAPER.gamma_multiply(0.7);
        for mark in 0..3 {
            let column = scatter(hex, 2 * mark) * 1.2 - 0.6;
            let row = (mark as f32 - 1.0) * 0.45 + scatter(hex, 2 * mark + 1) * 0.3 - 0.15;
            let at = self.place.offset(hex, column, row);
            let size = (self.place.radius * 0.035).max(0.8);
            self.painter.circle_filled(at, size, ink);
        }
    }

    pub(super) fn frontier(&self, hex: Hex) {
        if !self.map().tiles.contains_key(&hex) {
            return;
        }
        for side in 0..SIDES {
            let beyond = neighbor(hex, side, self.map().size);
            if beyond.is_some_and(|at| !self.map().tiles.contains_key(&at)) {
                let edge = self.edge(hex, side, 1.0);
                self.painter
                    .line_segment(edge, Stroke::new(1.5, theme::SOFT_INK));
            }
        }
    }

    fn terrain(&self, hex: Hex, terrain: Terrain, ink: Color32) {
        let is_bare = terrain == Terrain::Plain && !self.shows_glyphs();
        if self.shows_yields() || self.has_city(hex) || is_bare {
            return;
        }
        symbols::sketch(
            self.painter,
            symbols::of_terrain(terrain),
            self.place.offset(hex, 0.0, FEATURE_ROW),
            self.place.radius * 0.34,
            ink,
        );
    }

    pub(super) fn improvement(&self, hex: Hex) {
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
        let is_find = resource.is_some() || tile.wonder.is_some() || tile.ruins;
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
        } else if let Some(improvement) = tile.improvement {
            (symbols::of_improvement(improvement), waiting)
        } else {
            return;
        };
        let visible = self.map().visible.contains(&hex);
        let shade = |color: Color32| if visible { color } else { faded(color) };
        let at = self.place.offset(hex, 0.0, FOOT_ROW);
        let radius = self.place.radius * 0.18;
        let edge = if is_find {
            Stroke::new((radius * 0.2).max(1.0), shade(theme::INK))
        } else {
            Stroke::NONE
        };
        self.painter.circle(at, radius * 1.35, shade(fill), edge);
        symbols::draw(self.painter, symbol, at, radius, shade(ink));
    }

    fn hatch(&self, hex: Hex) {
        let center = self.place.center_of(hex);
        let reach = self.place.radius * 0.8;
        let along = Vec2::angled(-std::f32::consts::FRAC_PI_4);
        let stroke = Stroke::new(1.0, theme::SOFT_INK.gamma_multiply(0.28));
        let lines = if self.shows_glyphs() { 2 } else { 1 };
        for step in -lines..=lines {
            let away = reach * 0.8 * step as f32 / lines as f32;
            let half = (reach * reach - away * away).sqrt();
            let middle = center + along.rot90() * away;
            self.painter
                .line_segment([middle - along * half, middle + along * half], stroke);
        }
    }

    pub(super) fn rivers(&self) {
        let stroke = Stroke::new((self.place.radius * 0.13).max(2.0), theme::RIVER);
        for &[bank, other] in &self.map().rivers {
            if let Some([from, to]) = self.shared_edge(bank, other) {
                self.painter.line_segment([from, to], stroke);
                for end in [from, to] {
                    self.painter
                        .circle_filled(end, stroke.width / 2.0, stroke.color);
                }
            }
        }
    }

    fn shared_edge(&self, hex: Hex, other: Hex) -> Option<[Pos2; 2]> {
        let size = self.map().size;
        let side = (0..SIDES).find(|&side| neighbor(hex, side, size) == Some(other))?;
        Some(self.edge(hex, side, 1.0))
    }

    pub(super) fn edge(&self, hex: Hex, side: usize, scale: f32) -> [Pos2; 2] {
        let corners = self.place.corners_scaled(hex, scale);
        [corners[side], corners[(side + 1) % SIDES]]
    }

    pub(super) fn borders(&self, shown: &[Hex]) {
        let owned: Vec<_> = shown
            .iter()
            .map(|&hex| (hex, self.owner(hex)))
            .filter(|&(_, owner)| owner != Owner::Nobody)
            .collect();
        for &(hex, owner) in &owned {
            for side in self.outer_sides(hex, owner) {
                self.band(hex, side, owner);
            }
            if owner != Owner::Player {
                self.stud(hex, owner);
            }
        }
        for &(hex, owner) in &owned {
            for side in self.outer_sides(hex, owner) {
                self.border(hex, side, owner);
            }
        }
    }

    fn outer_sides(&self, hex: Hex, owner: Owner) -> impl Iterator<Item = usize> + use<'_> {
        (0..SIDES).filter(move |&side| {
            let beyond = neighbor(hex, side, self.map().size);
            beyond.is_none_or(|at| self.owner(at) != owner)
        })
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
            .filter(|&at| self.owner(at) == owner)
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
