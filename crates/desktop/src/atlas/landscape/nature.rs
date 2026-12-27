use eframe::egui::{Color32, Vec2, vec2};
use sim::{Climate, Feature, Terrain};

use super::super::pen::{Pen, Point, arc, dome, oval};
use super::stage::{Stage, slots};
use crate::theme::{self, rgb};

const EARTH: Color32 = rgb(0xb98a4e);
const ROCK: Color32 = rgb(0xc7b8a6);
const BARK: Color32 = rgb(0x6d4d33);
const POOL: Color32 = rgb(0x6cc0dc);
const LUSH: Color32 = rgb(0x86b85c);
const SILT: Color32 = rgb(0x4f7d3a);

pub(super) fn plan(stage: &mut Stage) {
    let is_worked = stage.plot.improvement.is_some();
    match (stage.plot.land.terrain, stage.plot.land.feature) {
        (Terrain::Woodland, _) => woods(stage, is_worked),
        (Terrain::Hill, _) => hills(stage, is_worked),
        (Terrain::Mountain, _) => mountains(stage),
        (Terrain::Coast, _) => waves(stage),
        (Terrain::Plain, _) if is_worked => {}
        (Terrain::Plain, Some(Feature::Oasis)) => oasis(stage),
        (Terrain::Plain, Some(Feature::Marsh)) => marsh(stage),
        (Terrain::Plain, Some(Feature::Floodplain)) => floodplain(stage),
        (Terrain::Plain, None) => plain(stage),
    }
}

fn woods(stage: &mut Stage, has_clearing: bool) {
    let climate = stage.climate();
    let site = stage.site();
    let is_sparse = matches!(climate, Climate::Steppe | Climate::Desert);
    let (spacing, size) = match (stage.is_close, is_sparse) {
        (true, false) => (0.31, 0.2),
        (true, true) => (0.42, 0.21),
        (false, false) => (0.46, 0.29),
        (false, true) => (0.56, 0.29),
    };
    for (index, slot) in slots(spacing) {
        let at = stage.near(slot, 100 + index, spacing * 0.6);
        let is_cleared = has_clearing && (at - site.center).length() < 0.46 * site.scale;
        if is_cleared || !stage.is_free(at, 0.15) {
            continue;
        }
        let size = size * (0.85 + 0.4 * stage.chance(300 + index));
        let tone = stage.chance(400 + index);
        stage.stand(at, size, move |pen| tree(pen, climate, tone));
    }
}

fn tree(pen: &mut Pen, climate: Climate, tone: f32) {
    let green = theme::woods(climate);
    let green = if tone > 0.5 {
        green.lerp_to_gamma(Color32::WHITE, (tone - 0.5) * 0.3)
    } else {
        green.lerp_to_gamma(theme::INK, (0.5 - tone) * 0.4)
    };
    match climate {
        Climate::Cold => fir(pen, green),
        Climate::Tropical if tone > 0.55 => palm(pen),
        Climate::Desert => thorn(pen, green),
        Climate::Steppe => {
            pen.brush(&[(0.0, 0.0), (0.0, -0.7)], 0.13, BARK);
            let crown = [
                (-0.75, -0.72),
                (-0.5, -1.05),
                (0.0, -1.18),
                (0.5, -1.05),
                (0.75, -0.72),
            ];
            pen.shape(&crown, green);
        }
        Climate::Temperate | Climate::Tropical => {
            pen.brush(&[(0.0, 0.0), (0.0, -0.5)], 0.15, BARK);
            pen.disc((0.0, -0.9), 0.55, green);
            if pen.is_close() {
                pen.ink(&[(0.08, -0.54), (0.3, -0.68), (0.36, -0.94)]);
            }
        }
    }
}

fn fir(pen: &mut Pen, green: Color32) {
    pen.brush(&[(0.0, 0.0), (0.0, -0.4)], 0.14, BARK);
    pen.shape(&[(0.0, -1.7), (0.52, -0.25), (-0.52, -0.25)], green);
    if pen.is_close() {
        for step in 1..4 {
            let step = step as f32;
            let y = -1.7 + 0.42 * step;
            pen.ink(&[(0.04, y), (0.13 * step, y + 0.1)]);
        }
    }
}

fn thorn(pen: &mut Pen, green: Color32) {
    pen.bold(&[(0.0, 0.0), (0.04, -0.6)], 0.13);
    for (x, y) in [(-0.6, -1.0), (0.05, -1.35), (0.65, -0.95)] {
        pen.bold(&[(0.04, -0.6), (x, y)], 0.1);
        pen.disc((x, y), 0.16, green);
    }
}

fn palm(pen: &mut Pen) {
    let crown = (0.2, -1.15);
    pen.brush(&[(0.0, 0.0), (0.06, -0.6), crown], 0.13, BARK);
    let leaves = [
        (-0.6, -1.0),
        (-0.42, -1.55),
        (0.25, -1.75),
        (0.8, -1.5),
        (0.95, -0.95),
    ];
    for (x, y) in leaves {
        let middle = ((x + crown.0) / 2.0, (y + crown.1) / 2.0 - 0.12);
        pen.bold(&[crown, middle, (x, y)], 0.11);
    }
}

fn hills(stage: &mut Stage, is_worked: bool) {
    let climate = stage.climate();
    let rise = stage.soil().lerp_to_gamma(EARTH, 0.3);
    let close = [
        vec2(-0.36, -0.38),
        vec2(0.36, -0.3),
        vec2(-0.02, 0.06),
        vec2(-0.48, 0.38),
        vec2(0.44, 0.42),
    ];
    let far = [vec2(-0.34, -0.2), vec2(0.38, 0.02), vec2(-0.2, 0.46)];
    let (spots, size): (&[Vec2], _) = if stage.is_close {
        (&close, 0.36)
    } else {
        (&far, 0.46)
    };
    let kept = if is_worked { 2 } else { spots.len() };
    for (index, &spot) in (0..).zip(&spots[..kept]) {
        let at = stage.near(spot, 120 + index, 0.22);
        if stage.is_free(at, 0.2) {
            let size = size * (0.85 + 0.4 * stage.chance(320 + index));
            stage.stand(at, size, move |pen| hill(pen, climate, rise));
        }
    }
}

fn hill(pen: &mut Pen, climate: Climate, rise: Color32) {
    match climate {
        Climate::Temperate => mound(pen, rise),
        Climate::Tropical => {
            mound(pen, rise);
            let green = theme::woods(climate);
            for (x, y, size) in [(-0.5, -0.62, 0.24), (-0.1, -0.84, 0.28), (0.3, -0.72, 0.22)] {
                pen.disc((x, y), size, green);
            }
        }
        Climate::Steppe => mesa(pen, rise),
        Climate::Desert => dune(pen, rise),
        Climate::Cold => {
            mound(pen, rise);
            let cap = [
                (-0.62, -0.63),
                (-0.32, -0.76),
                (0.0, -0.8),
                (0.32, -0.76),
                (0.62, -0.63),
            ];
            pen.fill(&cap, Color32::WHITE);
            pen.fill(
                &[(-0.62, -0.63), (-0.2, -0.7), (-0.36, -0.3)],
                Color32::WHITE,
            );
            pen.fill(
                &[(-0.24, -0.7), (0.24, -0.7), (0.02, -0.36)],
                Color32::WHITE,
            );
            pen.fill(&[(0.2, -0.7), (0.62, -0.63), (0.4, -0.26)], Color32::WHITE);
            let edge = [
                (-0.62, -0.63),
                (-0.36, -0.3),
                (-0.22, -0.6),
                (0.02, -0.36),
                (0.22, -0.6),
                (0.4, -0.26),
                (0.62, -0.63),
            ];
            pen.ink(&edge);
        }
    }
}

fn mesa(pen: &mut Pen, rise: Color32) {
    let outline = [(-0.95, 0.0), (-0.62, -0.62), (0.62, -0.62), (0.95, 0.0)];
    pen.fill(&outline, rise);
    if pen.is_close() {
        for step in 0..6 {
            let x = -0.5 + step as f32 / 5.0;
            pen.ink(&[(x, -0.56), (x * 1.15, -0.2)]);
        }
    } else {
        pen.dark(&[(-0.62, -0.62), (0.62, -0.62), (0.74, -0.4), (-0.74, -0.4)]);
    }
    pen.ink(&outline);
}

fn dune(pen: &mut Pen, rise: Color32) {
    let crest = (0.2, -0.62);
    let foot = (-0.1, 0.0);
    let shaded = rise.lerp_to_gamma(theme::INK, 0.42);
    pen.fill(&[(-1.05, 0.0), crest, foot], rise);
    pen.fill(&[foot, crest, (1.05, 0.0)], shaded);
    pen.ink(&[(-1.05, 0.0), crest, (1.05, 0.0)]);
    pen.ink(&[crest, (0.24, -0.3), foot]);
}

fn mound(pen: &mut Pen, rise: Color32) {
    let steps = if pen.is_close() { 10 } else { 7 };
    let outline = dome(1.0, 0.8, steps);
    pen.fill(&outline, rise);
    pen.ink(&outline);
    let shades: &[(f32, f32)] = if pen.is_close() {
        &[(0.8, 0.42), (0.6, 0.34), (0.4, 0.26)]
    } else {
        &[(0.7, 0.4)]
    };
    for &(scale, share) in shades {
        let line = arc(scale, 0.8 * scale, share, 5);
        let line: Vec<_> = line
            .into_iter()
            .map(|(x, y)| (x + 0.06, y - 0.02))
            .collect();
        pen.ink(&line);
    }
}

fn mountains(stage: &mut Stage) {
    let rock = ROCK.lerp_to_gamma(stage.soil(), 0.2);
    let peaks = [
        (vec2(-0.4, -0.08), 0.46),
        (vec2(0.42, 0.0), 0.42),
        (vec2(0.0, 0.42), 0.66),
        (vec2(-0.55, 0.52), 0.34),
        (vec2(0.58, 0.56), 0.3),
    ];
    let count = if stage.is_close { 5 } else { 3 };
    for (index, (spot, size)) in (0..).zip(peaks).take(count) {
        let at = stage.near(spot, 140 + index, 0.2);
        let size = size * (0.88 + 0.3 * stage.chance(340 + index));
        let lean = stage.chance(350 + index) * 0.3 - 0.15;
        stage.stand(at, size, move |pen| peak(pen, rock, lean));
    }
}

fn peak(pen: &mut Pen, rock: Color32, lean: f32) {
    let tip = (lean, -1.55);
    let foot = (lean + 0.18, 0.0);
    let lit = rock.lerp_to_gamma(Color32::WHITE, 0.25);
    let shaded = rock.lerp_to_gamma(theme::INK, 0.3);
    pen.fill(&[(-0.95, 0.0), tip, foot], lit);
    pen.fill(&[foot, tip, (0.95, 0.0)], shaded);
    pen.ink(&[(-0.95, 0.0), (-0.6, -0.5), (-0.45, -0.62), tip]);
    pen.ink(&[tip, (0.45, -0.75), (0.6, -0.45), (0.95, 0.0)]);
    let hatches = if pen.is_close() {
        let ridge = [(0.1, -1.1), (-0.02, -0.75), (0.14, -0.35)];
        let ridge = ridge.map(|(x, y)| (lean + x, y));
        pen.ink(&[tip, ridge[0], ridge[1], ridge[2]]);
        6
    } else {
        4
    };
    for step in 1..hatches {
        let share = step as f32 / hatches as f32;
        let x = lean + (0.95 - lean) * share;
        let y = -1.55 * (1.0 - share);
        pen.ink(&[(x - 0.03, y + 0.12), (x - 0.2, (y + 0.62).min(0.0))]);
    }
}

fn waves(stage: &mut Stage) {
    if stage.plot.shores().contains(&true) {
        return;
    }
    for index in 0..2 {
        let spot = vec2(0.0, index as f32 * 0.7 - 0.3);
        let at = stage.near(spot, 160 + index, 0.8) * vec2(1.0, 0.8);
        stage.stand(at, 0.2, |pen| {
            let wave = [
                (-1.0, 0.1),
                (-0.6, -0.12),
                (-0.1, 0.1),
                (0.3, -0.12),
                (0.8, 0.08),
            ];
            let color = theme::SEA.lerp_to_gamma(theme::SEPIA, 0.5);
            pen.brush(&wave, 0.15, color);
        });
    }
}

fn plain(stage: &mut Stage) {
    let climate = stage.climate();
    let mark = stage.soil().lerp_to_gamma(theme::SEPIA, 0.8);
    let (spacing, size, share) = if stage.is_close {
        (0.44, 0.14, 0.7)
    } else {
        (0.66, 0.2, 0.85)
    };
    for (index, slot) in slots(spacing) {
        let at = stage.near(slot, 180 + index, 0.34);
        if stage.is_free(at, 0.12) && stage.chance(360 + index) < share {
            stage.stand(at, size, move |pen| tuft(pen, climate, mark));
        }
    }
}

fn tuft(pen: &mut Pen, climate: Climate, color: Color32) {
    let blades: &[&[Point]] = match climate {
        Climate::Desert => &[&[
            (-1.6, 0.25),
            (-0.8, -0.2),
            (0.0, -0.3),
            (0.8, -0.1),
            (1.5, 0.3),
        ]],
        Climate::Cold => &[&[(-0.8, 0.0), (0.8, 0.0)], &[(-0.3, 0.5), (1.0, 0.5)]],
        Climate::Steppe => &[
            &[(-0.75, 0.4), (-0.6, -0.9)],
            &[(-0.25, 0.4), (-0.1, -1.2)],
            &[(0.25, 0.4), (0.4, -0.9)],
            &[(0.75, 0.4), (0.9, -1.2)],
        ],
        Climate::Tropical => &[
            &[(-0.1, 0.4), (-0.6, -0.5), (-1.2, -0.3)],
            &[(0.0, 0.4), (0.0, -0.9)],
            &[(0.1, 0.4), (0.6, -0.5), (1.2, -0.3)],
        ],
        Climate::Temperate => &[
            &[(-0.15, 0.4), (-0.75, -0.6)],
            &[(0.0, 0.4), (0.0, -0.6)],
            &[(0.15, 0.4), (0.75, -0.6)],
        ],
    };
    for blade in blades {
        pen.brush(blade, 0.16, color);
    }
}

fn oasis(stage: &mut Stage) {
    let green = theme::climate(Climate::Tropical).lerp_to_gamma(LUSH, 0.4);
    stage.lay(move |pen| {
        pen.fill(&oval(0.56, 0.4, 16), green);
        pool(pen, 0.32, 0.18);
    });
    let palms = [
        vec2(-0.44, -0.08),
        vec2(0.42, -0.12),
        vec2(0.2, -0.3),
        vec2(-0.25, -0.28),
        vec2(0.5, 0.18),
        vec2(-0.4, 0.24),
    ];
    for (index, spot) in (0..).zip(palms) {
        let at = stage.near(spot, 200 + index, 0.08);
        stage.stand(at, 0.26, palm);
    }
}

pub(super) fn pool(pen: &mut Pen, width: f32, height: f32) {
    pen.shape(&oval(width, height, 14), POOL);
}

fn marsh(stage: &mut Stage) {
    for (index, slot) in slots(0.5) {
        let at = stage.near(slot, 210 + index, 0.2);
        if stage.is_free(at, 0.2) {
            stage.stand(at, 0.2, move |pen| {
                if index % 2 == 0 {
                    pool(pen, 1.0, 0.42);
                }
                reeds(pen);
            });
        }
    }
}

fn reeds(pen: &mut Pen) {
    for (foot, tip) in [(-0.35, -0.6), (-0.05, -0.1), (0.25, 0.45)] {
        pen.bold(&[(foot, 0.1), (tip, -0.95)], 0.1);
    }
}

fn floodplain(stage: &mut Stage) {
    let silt = theme::climate(Climate::Tropical).lerp_to_gamma(SILT, 0.8);
    let spacing = if stage.is_close { 0.4 } else { 0.56 };
    for (index, slot) in slots(spacing) {
        let at = stage.near(slot, 230 + index, 0.2);
        if stage.is_free(at, 0.14) {
            stage.stand(at, 0.17, move |pen| {
                let ripple = [(-1.1, 0.15), (-0.3, 0.05), (0.4, 0.2), (1.1, 0.1)];
                pen.brush(&ripple, 0.24, silt);
                if index % 2 == 0 {
                    reeds(pen);
                }
            });
        }
    }
}
