use eframe::egui::{Color32, Vec2, vec2};
use sim::{Climate, Hex};

use super::super::edges::{Line, nudge, scatter};
use super::super::pen::Pen;
use super::{Layer, Piece, Plot};
use crate::theme;

const QUARTERS_TO_A_ROW: i32 = 6;
const TOWN_ROOM: f32 = 0.62;
const QUIET: f32 = 0.62;
const REMEMBERED: f32 = 0.62;
const REMEMBERED_AND_QUIET: f32 = 0.8;
const REMEMBERED_TOWN: f32 = 0.55;

const CROWN: Vec2 = vec2(0.0, -0.18);
const SITE: Vec2 = vec2(0.0, 0.12);
const BESIDE_A_ROAD: f32 = 0.45;
const SMALLER: f32 = 0.74;

struct Item {
    layer: Layer,
    foot: f32,
    at: Vec2,
    size: f32,
    veiled: f32,
    draw: Box<dyn FnOnce(&mut Pen)>,
}

#[derive(Clone, Copy)]
pub(super) struct Site {
    pub(super) center: Vec2,
    pub(super) scale: f32,
}

pub(super) struct Stage<'a> {
    pub(super) plot: &'a Plot,
    pub(super) is_close: bool,
    roads: Vec<Vec<Vec2>>,
    rivers: Vec<Line>,
    veiled: f32,
    items: Vec<Item>,
}

impl<'a> Stage<'a> {
    pub(super) fn new(plot: &'a Plot, is_close: bool) -> Self {
        let veiled = match (plot.is_visible, plot.is_quiet) {
            (true, false) => 0.0,
            (true, true) => QUIET,
            (false, false) => REMEMBERED,
            (false, true) => REMEMBERED_AND_QUIET,
        };
        Self {
            plot,
            is_close,
            roads: plot.road_lines(),
            rivers: plot.river_lines().collect(),
            veiled,
            items: Vec::new(),
        }
    }

    pub(super) fn hex(&self) -> Hex {
        self.plot.hex
    }

    pub(super) fn climate(&self) -> Climate {
        self.plot.land.climate
    }

    pub(super) fn chance(&self, salt: u32) -> f32 {
        scatter(self.hex(), salt)
    }

    pub(super) fn near(&self, slot: Vec2, salt: u32, reach: f32) -> Vec2 {
        slot + nudge(self.hex(), salt) * reach
    }

    pub(super) fn soil(&self) -> Color32 {
        theme::climate(self.climate())
    }

    pub(super) fn is_free(&self, at: Vec2, room: f32) -> bool {
        let ways = self.roads.iter().map(Vec::as_slice);
        let mut ways = ways.chain(self.rivers.iter().map(|line| line.as_slice()));
        let is_crossed = ways.any(|line| {
            let mut spots = [at, at + CROWN].into_iter();
            spots.any(|spot| distance(spot, line) < room)
        });
        !is_crossed && (self.plot.town.is_none() || at.length() > TOWN_ROOM)
    }

    pub(super) fn site(&self) -> Site {
        let corners = [1, 2, 0, 4, 3, 5]
            .map(|corner| Vec2::angled((60.0 * corner as f32 + 30.0).to_radians()) * BESIDE_A_ROAD);
        let clearance = |at: Vec2| {
            let lines = self.roads.iter().map(|line| distance(at, line));
            lines.fold(f32::INFINITY, f32::min)
        };
        if self.roads.is_empty() {
            return Site {
                center: SITE,
                scale: 1.0,
            };
        }
        let widest = corners.into_iter().rev();
        let widest = widest.max_by(|&a, &b| clearance(a).total_cmp(&clearance(b)));
        Site {
            center: widest.unwrap_or(SITE),
            scale: SMALLER,
        }
    }

    fn picture(&self, foot: f32) -> Layer {
        let row = QUARTERS_TO_A_ROW * i32::from(self.plot.hex.row);
        Layer::Pictures(row + depth(foot))
    }

    pub(super) fn stand(&mut self, at: Vec2, size: f32, draw: impl FnOnce(&mut Pen) + 'static) {
        self.items.push(Item {
            layer: self.picture(at.y),
            foot: at.y,
            at,
            size,
            veiled: self.veiled,
            draw: Box::new(draw),
        });
    }

    pub(super) fn build(&mut self, at: Vec2, size: f32, draw: impl FnOnce(&mut Pen) + 'static) {
        self.items.push(Item {
            layer: self.picture(at.y),
            foot: at.y,
            at,
            size,
            veiled: self.veiled_town(),
            draw: Box::new(draw),
        });
    }

    pub(super) fn lay(&mut self, draw: impl FnOnce(&mut Pen) + 'static) {
        self.items.push(Item {
            layer: Layer::Fields,
            foot: 0.0,
            at: Vec2::ZERO,
            size: 1.0,
            veiled: self.veiled,
            draw: Box::new(draw),
        });
    }

    pub(super) fn pave(&mut self, at: Vec2, draw: impl FnOnce(&mut Pen) + 'static) {
        self.items.push(Item {
            layer: self.picture(-1.0),
            foot: -1.0,
            at,
            size: 1.0,
            veiled: self.veiled_town(),
            draw: Box::new(draw),
        });
    }

    fn veiled_town(&self) -> f32 {
        if self.plot.is_visible {
            0.0
        } else {
            REMEMBERED_TOWN
        }
    }

    pub(super) fn drawn(mut self, pen: &mut Pen) -> Vec<Piece> {
        self.items.sort_by(|a, b| {
            let layers = a.layer.cmp(&b.layer);
            layers.then(a.foot.total_cmp(&b.foot))
        });
        let ground = self.plot.ground();
        let mut pieces: Vec<Piece> = Vec::new();
        let mut current = None;
        for item in self.items {
            let layer = item.layer;
            if let Some(before) = current.replace(layer)
                && before != layer
            {
                pieces.push(Piece {
                    layer: before,
                    mesh: pen.finished(),
                });
            }
            pen.veil(ground, item.veiled);
            pen.stand(item.at, item.size);
            (item.draw)(pen);
        }
        pieces.extend(current.map(|layer| Piece {
            layer,
            mesh: pen.finished(),
        }));
        pieces
    }
}

fn depth(foot: f32) -> i32 {
    let quarter = ((foot + 1.0) * 4.0).floor() as i32;
    match quarter.clamp(0, QUARTERS_TO_A_ROW + 1) {
        among_the_row @ 2..=5 => among_the_row.min(2),
        shared_with_another_row => shared_with_another_row,
    }
}

fn distance(at: Vec2, line: &[Vec2]) -> f32 {
    let steps = line.array_windows().map(|&[from, to]| {
        let along = to - from;
        let share = (at - from).dot(along) / along.length_sq().max(1e-6);
        (at - from - along * share.clamp(0.0, 1.0)).length()
    });
    steps.fold(f32::INFINITY, f32::min)
}

pub(super) fn slots(spacing: f32) -> impl Iterator<Item = (u32, Vec2)> {
    let down = spacing * 0.87;
    let rows = (0.92 / down) as i32;
    let columns = (0.86 / spacing) as i32 + 1;
    let slots = (-rows..=rows).flat_map(move |row| {
        let shift = if row % 2 == 0 { 0.0 } else { 0.5 };
        (-columns..=columns)
            .map(move |column| vec2((column as f32 + shift) * spacing, row as f32 * down))
    });
    let is_inside = |at: &Vec2| at.x.abs() < 0.86 && at.y.abs() < 1.0 - at.x.abs() / 1.732;
    (0..).zip(slots.filter(is_inside))
}
