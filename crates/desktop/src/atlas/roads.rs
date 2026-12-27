use std::array::from_fn;

use eframe::egui::{Color32, Pos2, Rect, Shape, Stroke, Vec2};
use sim::{Hex, KnownLink, Place, RoadCondition};

use super::Atlas;
use super::edges::Lanes;
use crate::camera::{SIDES, neighbor};
use crate::network::{self, LinkState};
use crate::symbols::{self, Symbol};
use crate::theme;

const BACKING: f32 = 0.7;

impl Atlas<'_> {
    fn road(&self, hex: Hex) -> Option<RoadCondition> {
        self.map().tiles.get(&hex)?.tile.road
    }

    fn lanes(&self, hex: Hex) -> Lanes {
        let roads = from_fn(|side| {
            let next = neighbor(hex, side, self.map().size);
            next.is_some_and(|next| self.road(next).is_some())
        });
        Lanes::new(hex, &roads, self.has_city(hex))
    }

    fn lane(&self, hex: Hex, toward: Hex) -> Option<Vec<Pos2>> {
        let size = self.map().size;
        let side = (0..SIDES).find(|&side| neighbor(hex, side, size) == Some(toward))?;
        let lane = self.lanes(hex).toward(side).into_iter();
        Some(lane.map(|at| self.place.offset(hex, at.x, at.y)).collect())
    }

    fn hub(&self, hex: Hex) -> Pos2 {
        let hub = self.lanes(hex).hub();
        self.place.offset(hex, hub.x, hub.y)
    }

    pub(super) fn connections(&self) {
        let view = self.scene.view;
        let used = network::used(view);
        let obstacles = network::obstacles(view);
        let near = self.place.area.expand(2.0 * self.place.radius);
        let links = view.observation.links.iter();
        let mut links: Vec<_> = links
            .filter(|known| {
                let mut hexes = known.link.hexes.iter();
                hexes.any(|&at| near.contains(self.place.center_of(at)))
            })
            .map(|known| (known, LinkState::of(known, &used)))
            .collect();
        links.sort_by_key(|&(_, state)| state == LinkState::InUse);
        for &(known, state) in &links {
            self.link(known, state);
        }
        for (known, state) in links {
            let is_obstacle = obstacles.contains(&known.link.id);
            let (symbol, color, at) = match state {
                LinkState::Closed => (symbols::CLOSED, theme::FOREIGN, self.gate(known)),
                LinkState::Damaged => (symbols::BROKEN, theme::WARNING, self.break_in(known)),
                LinkState::InUse | LinkState::Open => continue,
            };
            self.obstacle(symbol, color, at, is_obstacle);
        }
    }

    fn strokes(&self, known: &KnownLink) -> Vec<Vec<Pos2>> {
        let link = &known.link;
        let along = link.hexes.array_windows().filter_map(|&[from, to]| {
            let mut stroke = self.lane(to, from)?;
            stroke.reverse();
            stroke.pop();
            stroke.extend(self.lane(from, to)?);
            Some(stroke)
        });
        let ends = link.ends.iter().filter_map(|&end| match end {
            Place::Border { inside, outside } => self.lane(inside, outside),
            Place::At(_) | Place::DeadEnd(_) => None,
        });
        along.chain(ends).collect()
    }

    fn link(&self, known: &KnownLink, state: LinkState) {
        let radius = self.place.radius;
        let (width, color) = match state {
            LinkState::InUse => ((radius * 0.17).max(4.0), theme::OWN),
            LinkState::Open => ((radius * 0.08).max(2.0), theme::OWN),
            LinkState::Closed => ((radius * 0.1).max(2.5), theme::FOREIGN),
            LinkState::Damaged => ((radius * 0.1).max(2.5), theme::WARNING),
        };
        let strokes = self.strokes(known);
        for line in &strokes {
            let casing = Stroke::new(width + 2.4, theme::PAPER);
            self.painter.add(Shape::line(line.clone(), casing));
        }
        for line in strokes {
            let stroke = Stroke::new(width, color);
            if state != LinkState::InUse && !self.map().is_certain(known) {
                self.dotted(&line, width * 0.5, color);
            } else if matches!(state, LinkState::InUse | LinkState::Open) {
                for end in [line[0], line[line.len() - 1]] {
                    self.painter.circle_filled(end, width / 2.0, color);
                }
                self.painter.add(Shape::line(line, stroke));
            } else {
                let dash = radius * 0.2;
                self.painter
                    .extend(Shape::dashed_line(&line, stroke, dash, dash * 0.7));
            }
        }
    }

    fn gate(&self, known: &KnownLink) -> Pos2 {
        let mut borders = known.link.ends.iter().filter_map(|&end| match end {
            Place::Border { inside, outside } => Some(self.lane(inside, outside)?[0]),
            Place::At(_) | Place::DeadEnd(_) => None,
        });
        borders.next().unwrap_or_else(|| self.middle(known))
    }

    fn break_in(&self, known: &KnownLink) -> Pos2 {
        let mut hexes = known.link.hexes.iter();
        let damaged = hexes.find(|&&at| self.road(at) == Some(RoadCondition::Damaged));
        damaged.map_or_else(|| self.middle(known), |&at| self.hub(at))
    }

    fn middle(&self, known: &KnownLink) -> Pos2 {
        let hexes = &known.link.hexes;
        let middle = hexes.len() / 2;
        if hexes.len() % 2 == 1 {
            return self.hub(hexes[middle]);
        }
        let border = self.lane(hexes[middle], hexes[middle - 1]);
        border.map_or_else(|| self.hub(hexes[middle]), |lane| lane[0])
    }

    fn obstacle(&self, symbol: Symbol, color: Color32, at: Pos2, blocks_a_city: bool) {
        let radius = (self.place.radius * 0.16).max(5.0);
        let (fill, ink) = if blocks_a_city {
            (color, Color32::WHITE)
        } else {
            (theme::PAPER, color)
        };
        self.painter
            .circle(at, radius, fill, Stroke::new(1.5, color));
        symbols::draw(self.painter, symbol, at, radius * 0.62, ink);
    }

    pub(super) fn backing(&self, bounds: &[Rect]) -> Shape {
        let whole = bounds
            .iter()
            .fold(Rect::NOTHING, |all, rect| all.union(*rect));
        let whole = whole.expand2(Vec2::new(2.0, 0.0));
        Shape::rect_filled(whole, 2.0, theme::PAPER.gamma_multiply(BACKING))
    }
}
