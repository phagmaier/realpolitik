use eframe::egui::{Color32, Vec2, vec2};

use super::super::pen::{Pen, Point, dome, oval};
use super::Town;
use super::nature::pool;
use super::stage::{Site, Stage, slots};
use crate::theme::{self, rgb};

const TILES: Color32 = rgb(0xb5643f);
const THATCH: Color32 = rgb(0xc98a52);
const PLASTER: Color32 = rgb(0xf4e9d2);
const MARBLE: Color32 = rgb(0xfaf6ea);
const PAVING: Color32 = rgb(0xd9c7a3);
const DIGGINGS: Color32 = rgb(0xb79266);
const STONE: Color32 = rgb(0xe9e2d2);
const RUBBLE: Color32 = rgb(0x8c8a88);
const TIMBER: Color32 = rgb(0xb98a55);
const SOIL: Color32 = rgb(0xa8764a);
const FLEECE: Color32 = rgb(0xf6f2e6);
const EMBER: Color32 = rgb(0xe8762c);
const CROPS: [Color32; 5] = [
    rgb(0xe2c04f),
    rgb(0x9dbb4e),
    rgb(0xc99a4a),
    rgb(0xd9d06e),
    rgb(0x7fae55),
];
const HIDES: [Color32; 2] = [rgb(0xe3c48f), rgb(0xcf9f66)];

const TOWN: Vec2 = vec2(0.0, -0.2);
const TOWN_ABOVE_ITS_BANNER: Vec2 = vec2(0.0, -0.44);
const FLATTENED: f32 = 0.82;
const HALL_FROM: u32 = 4;
const WALL_FROM: u32 = 7;
const GREAT_HALL_FROM: u32 = 10;

pub(super) fn plan(stage: &mut Stage) {
    match (stage.plot.town, stage.plot.improvement) {
        (Some(town), _) => settle(stage, town),
        (None, Some(improvement)) => match improvement.id() {
            "farm" => fields(stage),
            "plantation" => plantation(stage),
            "pasture" => pasture(stage),
            "mine" => raise(stage, 0.62, mine),
            "quarry" => raise(stage, 0.62, quarry),
            "camp" => camp(stage),
            "well" => raise(stage, 0.6, derrick),
            _ => raise(stage, 0.36, workshop),
        },
        (None, None) => {}
    }
}

fn raise(stage: &mut Stage, size: f32, draw: fn(&mut Pen)) {
    let Site { center, scale } = stage.site();
    stage.stand(center + vec2(0.0, 0.3 * scale), size * scale, draw);
}

fn fields(stage: &mut Stage) {
    let turn = Vec2::angled(stage.chance(500) * 0.9 - 0.45);
    let split = 0.1 + 0.2 * stage.chance(501);
    let parcels = [
        (-0.62, -0.56, split - 0.25, -0.05),
        (split - 0.2, -0.56, 0.62, -0.05),
        (-0.68, 0.0, -split, 0.56),
        (0.05 - split, 0.0, 0.66, 0.56),
    ];
    let first = (stage.chance(502) * CROPS.len() as f32) as usize;
    let furrows = if stage.is_close { 5 } else { 3 };
    stage.lay(move |pen| {
        let turned = |x: f32, y: f32| {
            let at = turn * x + turn.rot90() * y;
            (at.x, at.y)
        };
        for (index, (left, top, right, bottom)) in parcels.into_iter().enumerate() {
            let corners = [
                turned(left, top),
                turned(right, top),
                turned(right, bottom),
                turned(left, bottom),
            ];
            pen.shape(&corners, CROPS[(first + 2 * index) % CROPS.len()]);
            for furrow in 1..furrows {
                let share = furrow as f32 / furrows as f32;
                let line = if index % 3 == 0 {
                    let y = top + (bottom - top) * share;
                    [turned(left + 0.03, y), turned(right - 0.03, y)]
                } else {
                    let x = left + (right - left) * share;
                    [turned(x, top + 0.03), turned(x, bottom - 0.03)]
                };
                pen.bold(&line, 0.028);
            }
        }
    });
    stage.stand(vec2(0.5, -0.38), 0.17, |pen| house(pen, TILES, 1.0));
}

fn plantation(stage: &mut Stage) {
    let soil = stage.soil().lerp_to_gamma(SOIL, 0.4);
    let bush = rgb(0x6f8f5f);
    let (rows, columns) = if stage.is_close { (4, 6) } else { (3, 4) };
    stage.lay(move |pen| {
        let plot = [(-0.6, -0.5), (0.62, -0.5), (0.68, 0.52), (-0.66, 0.52)];
        pen.shape(&plot, soil);
        let (down, across) = (1.0 / rows as f32, 1.24 / columns as f32);
        for row in 0..rows {
            for column in 0..columns {
                let x = across * (column as f32 + 0.5) - 0.62;
                let y = down * (row as f32 + 0.5) - 0.49;
                pen.disc((x, y), 0.38 * across.min(down), bush);
            }
        }
    });
}

fn pasture(stage: &mut Stage) {
    let grass = stage.soil().lerp_to_gamma(rgb(0xb8d87c), 0.4);
    let spots = [
        vec2(-0.36, -0.12),
        vec2(0.0, -0.26),
        vec2(0.36, -0.1),
        vec2(-0.2, 0.2),
        vec2(0.26, 0.2),
    ];
    let herd: Vec<_> = (0..)
        .zip(spots)
        .map(|(index, spot)| stage.near(spot, 250 + index, 0.12))
        .collect();
    stage.lay(move |pen| {
        let mut fence = vec![
            (-0.62, -0.28),
            (-0.1, -0.52),
            (0.6, -0.34),
            (0.66, 0.26),
            (0.08, 0.5),
            (-0.62, 0.3),
        ];
        pen.fill(&fence, grass);
        fence.push(fence[0]);
        pen.bold(&fence, 0.035);
        for &[from, to] in fence.array_windows() {
            for share in [0.0, 0.33, 0.67] {
                let x = from.0 + (to.0 - from.0) * share;
                let y = from.1 + (to.1 - from.1) * share;
                pen.bold(&[(x, y + 0.04), (x, y - 0.09)], 0.035);
            }
        }
        for at in herd {
            animal(pen, at);
        }
    });
}

fn animal(pen: &mut Pen, Vec2 { x, y }: Vec2) {
    for leg in [-0.045, 0.045] {
        pen.bold(&[(x + leg, y), (x + leg, y + 0.1)], 0.024);
    }
    for part in [-0.035, 0.035] {
        pen.disc((x + part, y), 0.062, FLEECE);
    }
    pen.spot((x + 0.105, y - 0.025), 0.034);
}

fn mine(pen: &mut Pen) {
    let mound = dome(1.05, 1.2, 12);
    pen.fill(&mound, DIGGINGS);
    pen.ink(&mound);
    let mouth = [(-0.42, 0.02), (-0.36, -0.62), (0.36, -0.62), (0.42, 0.02)];
    pen.dark(&mouth);
    pen.brush(&mouth, 0.12, TIMBER);
    for (x, y, size) in [(0.8, 0.12, 0.15), (0.98, 0.16, 0.1), (0.66, 0.2, 0.11)] {
        pen.disc((x, y), size, RUBBLE);
    }
}

fn quarry(pen: &mut Pen) {
    let ledges = [(1.0, 0.0), (0.72, 0.18), (0.46, 0.4)];
    for (reach, shade) in ledges {
        let ledge = oval(reach, 0.62 * reach, 14);
        let ledge: Vec<_> = ledge.into_iter().map(|(x, y)| (x, y - 0.5)).collect();
        pen.shape(&ledge, STONE.lerp_to_gamma(theme::INK, shade));
    }
    for (x, y) in [(-0.84, 0.16), (-0.6, 0.24), (-0.72, 0.0)] {
        pen.shape(&block(x - 0.13, x + 0.13, y, y - 0.18), Color32::WHITE);
    }
}

fn block(left: f32, right: f32, bottom: f32, top: f32) -> [Point; 4] {
    [(left, bottom), (left, top), (right, top), (right, bottom)]
}

fn camp(stage: &mut Stage) {
    let Site { center, scale } = stage.site();
    let tents = [(vec2(-0.22, 0.06), 0.34), (vec2(0.26, 0.22), 0.29)];
    for ((at, size), hide) in tents.into_iter().zip(HIDES) {
        stage.stand(center + at * scale, size * scale, move |pen| {
            tent(pen, hide);
        });
    }
    stage.stand(center + vec2(0.0, 0.34) * scale, 0.12, |pen| {
        pen.fill(&[(0.0, -0.9), (0.45, 0.1), (-0.45, 0.1)], EMBER);
    });
}

fn tent(pen: &mut Pen, hide: Color32) {
    let top = (0.0, -1.3);
    pen.shape(&[top, (0.8, 0.0), (-0.8, 0.0)], hide);
    let shaded = hide.lerp_to_gamma(theme::INK, 0.3);
    pen.fill(&[top, (0.8, 0.0), (0.24, 0.0)], shaded);
    pen.dark(&[(0.0, -0.75), (0.22, 0.0), (-0.22, 0.0)]);
    for lean in [-0.14, 0.14] {
        pen.bold(&[top, (lean, -1.55)], 0.08);
    }
}

fn derrick(pen: &mut Pen) {
    let legs = [(-0.55, 0.0), (-0.1, -1.5), (0.1, -1.5), (0.55, 0.0)];
    pen.bold(&legs, 0.1);
    pen.bold(&[(-0.42, -0.45), (0.42, -0.45)], 0.08);
    pen.bold(&[(-0.28, -0.9), (0.28, -0.9)], 0.08);
    pen.bold(&[(-0.42, -0.45), (0.28, -0.9)], 0.05);
    pool(pen, 0.4, 0.14);
}

fn workshop(pen: &mut Pen) {
    house(pen, THATCH, 1.1);
    pen.shape(&block(0.35, 0.6, -1.2, -1.75), RUBBLE);
}

fn house(pen: &mut Pen, roof: Color32, wide: f32) {
    let wall = 0.7 * wide;
    pen.shape(&block(-wall, wall, 0.0, -0.65), PLASTER);
    let eaves = 0.9 * wide;
    let ridge = 0.45 * wide;
    pen.shape(
        &[(-eaves, -0.6), (-ridge, -1.3), (ridge, -1.3), (eaves, -0.6)],
        roof,
    );
    if pen.is_close() {
        pen.dark(&block(-0.42 * wide, -0.14 * wide, 0.0, -0.36));
    }
}

fn settle(stage: &mut Stage, town: Town) {
    let middle = if stage.is_close {
        TOWN
    } else {
        TOWN_ABOVE_ITS_BANNER
    };
    let citizens = town.citizens as f32;
    let reach = (0.24 + 0.14 * citizens.sqrt()).min(0.84);
    let color = if town.is_own {
        theme::OWN
    } else {
        theme::FOREIGN
    };
    let has_wall = town.citizens >= WALL_FROM;
    stage.pave(middle, move |pen| streets(pen, reach, has_wall));
    let (spacing, size) = if stage.is_close {
        (0.235, 0.125)
    } else {
        (0.34, 0.18)
    };
    let mut spots: Vec<_> = slots(spacing)
        .map(|(index, slot)| (stage.near(slot, 260 + index, 0.07), index))
        .filter(|(at, _)| vec2(at.x, at.y / FLATTENED).length() < reach - 0.06)
        .collect();
    spots.sort_by(|(one, _), (other, _)| one.length().total_cmp(&other.length()));
    let houses = 2 + 2 * town.citizens as usize;
    for (at, index) in spots.into_iter().take(houses) {
        let pick = stage.chance(700 + index);
        let roof = match pick {
            0.55.. => color,
            0.25.. => TILES,
            _ => THATCH,
        };
        let wide = 0.85 + 0.3 * pick;
        stage.build(middle + at, size, move |pen| house(pen, roof, wide));
    }
    if town.citizens >= HALL_FROM {
        let size = if town.citizens >= GREAT_HALL_FROM {
            0.27
        } else {
            0.2
        };
        stage.build(middle + vec2(0.0, 0.1), size, move |pen| hall(pen, color));
    }
}

fn streets(pen: &mut Pen, reach: f32, has_wall: bool) {
    let mut ring = oval(reach, reach * FLATTENED, 18);
    pen.fill(&ring, PAVING);
    if has_wall {
        let towers: Vec<_> = ring.iter().step_by(3).copied().collect();
        ring.push(ring[0]);
        pen.bold(&ring, 0.06);
        for tower in towers {
            pen.disc(tower, 0.06, Color32::WHITE);
        }
    }
}

fn hall(pen: &mut Pen, color: Color32) {
    pen.shape(&block(-1.0, 1.0, 0.0, -0.14), MARBLE);
    let shade = MARBLE.lerp_to_gamma(theme::INK, 0.35);
    pen.fill(&block(-0.85, 0.85, -0.14, -0.85), shade);
    for x in [-0.75, -0.25, 0.25, 0.75] {
        pen.shape(&block(x - 0.1, x + 0.1, -0.14, -0.85), MARBLE);
    }
    pen.shape(&[(-1.05, -0.85), (0.0, -1.45), (1.05, -0.85)], color);
}
