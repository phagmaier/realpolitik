use eframe::egui::{Color32, Pos2, Rect, Shape, Stroke, Vec2};
use sim::{Hex, KnownLink, Place, RoadCondition};

use super::Atlas;
use super::ground::faded;
use crate::camera::{SIDES, neighbor};
use crate::network::{self, LinkState};
use crate::symbols::{self, Symbol};
use crate::theme;

const CAP_INSET: f32 = 0.4;
const UPPER_SIDES: [usize; 2] = [4, 5];

struct Pen {
    width: f32,
    color: Color32,
}

impl Atlas<'_> {
    fn road(&self, hex: Hex) -> Option<RoadCondition> {
        self.map().tiles.get(&hex)?.tile.road
    }

    fn road_sides(&self, hex: Hex) -> impl Iterator<Item = usize> + use<'_> {
        (0..SIDES).filter(move |&side| {
            let next = neighbor(hex, side, self.map().size);
            next.is_some_and(|next| self.road(next).is_some())
        })
    }

    pub(super) fn road_runs_behind_yields(&self, hex: Hex) -> bool {
        let mut sides = self.road_sides(hex);
        self.road(hex).is_some() && sides.any(|side| UPPER_SIDES.contains(&side))
    }

    pub(super) fn has_road(&self, hex: Hex) -> bool {
        self.road(hex).is_some()
    }

    fn middle_of_side(&self, hex: Hex, side: usize) -> Pos2 {
        let [from, to] = self.edge(hex, side, 1.0);
        from.lerp(to, 0.5)
    }

    pub(super) fn roads(&self, shown: &[Hex]) {
        let width = (self.place.radius * 0.17).max(3.6);
        let line = (self.place.radius * 0.035).max(0.9);
        let edge = Pen {
            width,
            color: theme::ROAD_EDGE,
        };
        let bed = Pen {
            width: width - 2.0 * line,
            color: theme::ROAD,
        };
        for pen in [edge, bed] {
            for &hex in shown {
                if let Some(condition) = self.road(hex) {
                    self.lay(hex, condition, &pen);
                }
            }
        }
    }

    fn lay(&self, hex: Hex, condition: RoadCondition, pen: &Pen) {
        let visible = &self.map().visible;
        let is_visible = visible.contains(&hex);
        let color = if is_visible {
            pen.color
        } else {
            faded(pen.color)
        };
        let center = self.place.center_of(hex);
        let mut sides = self.road_sides(hex).peekable();
        if sides.peek().is_none() && self.has_city(hex) {
            return;
        }
        if condition == RoadCondition::Damaged {
            if pen.color == theme::ROAD_EDGE {
                let stroke = Stroke::new(pen.width * 0.5, color);
                let dash = self.place.radius * 0.14;
                for side in sides {
                    let to = self.middle_of_side(hex, side);
                    let line = Shape::dashed_line(&[to, center], stroke, dash, dash);
                    self.painter.extend(line);
                }
            }
            return;
        }
        let stroke = Stroke::new(pen.width, color);
        for side in sides {
            let next = neighbor(hex, side, self.map().size);
            let twin = next.filter(|next| {
                self.road(*next) == Some(condition) && visible.contains(next) == is_visible
            });
            let to = match twin {
                Some(_) if side >= SIDES / 2 => continue,
                Some(next) => self.place.center_of(next),
                None => self.middle_of_side(hex, side),
            };
            self.painter.line_segment([center, to], stroke);
        }
        self.painter
            .circle_filled(center, pen.width / 2.0 - CAP_INSET, color);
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

    fn strokes(&self, known: &KnownLink) -> Vec<[Pos2; 2]> {
        let link = &known.link;
        let along = link.hexes.windows(2);
        let along = along.map(|pair| [pair[0], pair[1]].map(|at| self.place.center_of(at)));
        let ends = link.ends.iter().filter_map(|&end| match end {
            Place::Border { inside, .. } => {
                Some([self.place.center_of(inside), self.border_of(end)?])
            }
            Place::At(_) | Place::DeadEnd(_) => None,
        });
        along.chain(ends).collect()
    }

    fn border_of(&self, end: Place) -> Option<Pos2> {
        let Place::Border { inside, outside } = end else {
            return None;
        };
        let [inside, outside] = [inside, outside].map(|at| self.place.center_of(at));
        Some(inside.lerp(outside, 0.5))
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
        for &[from, to] in &strokes {
            self.painter
                .line_segment([from, to], Stroke::new(width + 2.4, theme::PAPER));
        }
        for [from, to] in strokes {
            let stroke = Stroke::new(width, color);
            if state != LinkState::InUse && !self.map().is_certain(known) {
                self.dotted(&[from, to], width * 0.5, color);
            } else if matches!(state, LinkState::InUse | LinkState::Open) {
                self.painter.line_segment([from, to], stroke);
                for end in [from, to] {
                    self.painter.circle_filled(end, width / 2.0, color);
                }
            } else {
                let dash = radius * 0.2;
                self.painter
                    .extend(Shape::dashed_line(&[from, to], stroke, dash, dash * 0.7));
            }
        }
    }

    fn gate(&self, known: &KnownLink) -> Pos2 {
        let ends = known.link.ends.iter();
        let mut borders = ends.filter_map(|&end| self.border_of(end));
        borders.next().unwrap_or_else(|| self.middle(known))
    }

    fn break_in(&self, known: &KnownLink) -> Pos2 {
        let mut hexes = known.link.hexes.iter();
        let damaged = hexes.find(|&&at| self.road(at) == Some(RoadCondition::Damaged));
        damaged.map_or_else(|| self.middle(known), |&at| self.place.center_of(at))
    }

    fn middle(&self, known: &KnownLink) -> Pos2 {
        let hexes = &known.link.hexes;
        let last = hexes.len() - 1;
        let [one, other] = [last / 2, last.div_ceil(2)].map(|index| hexes[index]);
        self.place
            .center_of(one)
            .lerp(self.place.center_of(other), 0.5)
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
        Shape::rect_filled(whole, 2.0, theme::PAPER.gamma_multiply(0.85))
    }
}
