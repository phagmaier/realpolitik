use std::array::from_fn;

use eframe::egui::{Vec2, vec2};
use sim::Hex;

use crate::camera::SIDES;

pub(super) const STEPS: usize = 4;
pub(super) const RIM: usize = SIDES * STEPS;

const WANDER: f32 = 0.2;
const LANE_WANDER: f32 = 0.24;
const LANE_STEPS: usize = 3;

pub(super) type Line = [Vec2; STEPS + 1];

fn chance(x: i32, y: i32, salt: u32) -> f32 {
    let mut mixed = (x as u32).wrapping_mul(0x9e37_79b1)
        ^ (y as u32).wrapping_mul(0x85eb_ca77)
        ^ salt.wrapping_mul(0xc2b2_ae3d);
    mixed = (mixed ^ (mixed >> 15)).wrapping_mul(0x2c1b_3c6d);
    mixed = (mixed ^ (mixed >> 12)).wrapping_mul(0x297a_2d39);
    ((mixed ^ (mixed >> 15)) & 0xffff) as f32 / 65_536.0
}

pub(super) fn scatter(hex: Hex, salt: u32) -> f32 {
    chance(i32::from(hex.column), i32::from(hex.row), salt)
}

pub(super) fn nudge(hex: Hex, salt: u32) -> Vec2 {
    vec2(
        scatter(hex, 2 * salt) - 0.5,
        scatter(hex, 2 * salt + 1) - 0.5,
    )
}

fn noise(at: Vec2, salt: u32) -> f32 {
    let (left, top) = (at.x.floor(), at.y.floor());
    let smooth = |share: f32| share * share * (3.0 - 2.0 * share);
    let (across, down) = (smooth(at.x - left), smooth(at.y - top));
    let (x, y) = (left as i32, top as i32);
    let row = |y| chance(x, y, salt) * (1.0 - across) + chance(x + 1, y, salt) * across;
    row(y) * (1.0 - down) + row(y + 1) * down
}

pub(super) fn grain(at: Vec2) -> f32 {
    noise(at, 1) * 0.55 + noise(at * 2.1, 2) * 0.3 + noise(at * 4.3, 3) * 0.15 - 0.5
}

fn corner_key(hex: Hex, corner: usize) -> (i32, i32) {
    let (x, y) = [(1, -1), (1, 1), (0, 2), (-1, 1), (-1, -1), (0, -2)][corner];
    let center = 2 * i32::from(hex.column) + i32::from(hex.row % 2);
    (center + x, 3 * i32::from(hex.row) + y)
}

fn corner_at(hex: Hex, corner: usize) -> Vec2 {
    let (x, y) = corner_key(hex, corner);
    let moved = vec2(chance(x, y, 4) - 0.5, chance(x, y, 5) - 0.5) * WANDER;
    Vec2::angled((60.0 * corner as f32 - 30.0).to_radians()) + moved
}

pub(super) fn side_line(hex: Hex, side: usize) -> Line {
    let corners = [side, (side + 1) % SIDES];
    let [from, to] = corners.map(|corner| corner_at(hex, corner));
    let [a, b] = corners.map(|corner| corner_key(hex, corner));
    let is_forward = a < b;
    let [low, high] = if is_forward { [from, to] } else { [to, from] };
    let across = (high - low).rot90() * WANDER;
    from_fn(|index| {
        let step = if is_forward { index } else { STEPS - index };
        let is_corner = step == 0 || step == STEPS;
        let bend = if is_corner {
            0.0
        } else {
            chance(a.0 + b.0, a.1 + b.1, 5 + step as u32) - 0.5
        };
        low + (high - low) * (step as f32 / STEPS as f32) + across * bend
    })
}

pub(super) fn rim(hex: Hex) -> [Vec2; RIM] {
    let sides: [Line; SIDES] = from_fn(|side| side_line(hex, side));
    from_fn(|index| sides[index / STEPS][index % STEPS])
}

fn part_way(line: Line, share: f32) -> Vec2 {
    let along = share * STEPS as f32;
    let step = (along as usize).min(STEPS - 1);
    line[step] + (line[step + 1] - line[step]) * (along - step as f32)
}

pub(super) fn contour(hex: Hex, side: usize, inset: f32, shores: &[bool; SIDES]) -> Line {
    let mut line = side_line(hex, side).map(|at| at * (1.0 - inset));
    let before = (side + SIDES - 1) % SIDES;
    let after = (side + 1) % SIDES;
    if !shores[before] {
        let mut back = side_line(hex, before);
        back.reverse();
        line[0] = part_way(back, inset);
    }
    if !shores[after] {
        line[STEPS] = part_way(side_line(hex, after), inset);
    }
    line
}

pub(super) struct Lanes {
    hex: Hex,
    heart: Vec2,
    through: Option<[usize; 2]>,
}

impl Lanes {
    pub(super) fn new(hex: Hex, roads: &[bool; SIDES], has_city: bool) -> Self {
        let sides: Vec<_> = (0..SIDES).filter(|&side| roads[side]).collect();
        let through = match sides[..] {
            [one, other] if !has_city => Some([one, other]),
            _ => None,
        };
        let heart = if has_city {
            Vec2::ZERO
        } else {
            nudge(hex, 10) * LANE_WANDER
        };
        Self {
            hex,
            heart,
            through,
        }
    }

    fn middle(&self, side: usize) -> Vec2 {
        side_line(self.hex, side)[STEPS / 2]
    }

    pub(super) fn hub(&self) -> Vec2 {
        self.through.map_or(self.heart, |ends| {
            let [one, other] = ends.map(|side| self.middle(side));
            (one + other) * 0.25 + self.heart * 0.5
        })
    }

    pub(super) fn toward(&self, side: usize) -> Vec<Vec2> {
        let from = self.middle(side);
        let beyond = self.through.and_then(|[one, other]| match side {
            _ if side == one => Some(other),
            _ if side == other => Some(one),
            _ => None,
        });
        let Some(beyond) = beyond else {
            return vec![from, self.hub()];
        };
        let to = self.middle(beyond);
        let along = |step: usize| {
            let share = step as f32 / LANE_STEPS as f32 / 2.0;
            let rest = 1.0 - share;
            from * rest * rest + self.heart * 2.0 * share * rest + to * share * share
        };
        (0..=LANE_STEPS).map(along).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camera::{neighbor, plane};
    use sim::MapSize;

    fn size() -> MapSize {
        serde_json::from_value(serde_json::json!({"columns": 12, "rows": 9})).unwrap()
    }

    fn sides() -> impl Iterator<Item = (Hex, usize, Hex)> {
        let hexes = (0..9).flat_map(|row| (0..12).map(move |column| Hex { column, row }));
        hexes.flat_map(|hex| {
            let next =
                (0..SIDES).filter_map(move |side| Some((side, neighbor(hex, side, size())?)));
            next.map(move |(side, next)| (hex, side, next))
        })
    }

    fn opposite(side: usize) -> usize {
        (side + SIDES / 2) % SIDES
    }

    #[test]
    fn neighbors_share_every_wandering_edge() {
        for (hex, side, next) in sides() {
            let mut back = side_line(next, opposite(side)).map(|at| at + plane(next) - plane(hex));
            back.reverse();
            for (one, other) in side_line(hex, side).into_iter().zip(back) {
                assert!((one - other).length() < 1e-3, "{hex} {side}");
            }
        }
    }

    #[test]
    fn a_road_meets_its_neighbor_on_the_edge_and_itself_in_the_middle() {
        for (hex, side, next) in sides() {
            for others in [
                vec![],
                vec![(side + 2) % SIDES],
                vec![(side + 1) % SIDES, opposite(side)],
            ] {
                let roads = from_fn(|at| at == side || others.contains(&at));
                let lanes = Lanes::new(hex, &roads, false);
                let lane = lanes.toward(side);
                let beyond = Lanes::new(next, &from_fn(|at| at == opposite(side)), false);
                let start = beyond.toward(opposite(side))[0] + plane(next) - plane(hex);
                assert!((lane[0] - start).length() < 1e-3, "{hex} {side}");
                assert!((*lane.last().unwrap() - lanes.hub()).length() < 1e-3);
                for other in others {
                    let end = *lanes.toward(other).last().unwrap();
                    assert!((end - lanes.hub()).length() < 1e-3, "{hex} {side}");
                }
            }
        }
    }
}
