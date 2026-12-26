use std::collections::BTreeMap;

use eframe::egui::Context;
use session::{Notice, Travel};
use sim::{ActorId, Hex, UnitId, UnitKind};

use crate::settings::Speed;

const STEP: f64 = 0.2;
const MARK: f64 = 0.9;

type Key = (ActorId, UnitId);

#[derive(Default)]
pub(crate) struct Motion {
    now: f64,
    speed: f64,
    moving: BTreeMap<Key, Journey>,
    marks: BTreeMap<Hex, f64>,
}

struct Journey {
    started: f64,
    kind: UnitKind,
    edges: Vec<[Hex; 2]>,
}

pub(super) struct Step {
    pub(super) from: Hex,
    pub(super) to: Hex,
    pub(super) fraction: f32,
}

impl Motion {
    pub(crate) fn start(
        &mut self,
        now: f64,
        speed: Speed,
        travel: Vec<Travel>,
        notices: &[Notice],
    ) {
        self.now = now;
        self.speed = match speed {
            Speed::Normal => 1.0,
            Speed::Short => 0.3,
            Speed::Off => {
                *self = Self::default();
                return;
            }
        };
        self.expire();
        for trip in travel {
            let journey = self
                .moving
                .entry((trip.owner, trip.unit))
                .or_insert_with(|| Journey {
                    started: now,
                    kind: trip.kind,
                    edges: Vec::new(),
                });
            journey.edges.extend(trip.path.array_windows().copied());
        }
        self.marks.extend(notices.iter().map(|n| (n.at, now)));
    }

    fn expire(&mut self) {
        self.moving.retain(|_, journey| {
            (self.now - journey.started) / (STEP * self.speed) < journey.edges.len() as f64
        });
        self.marks
            .retain(|_, start| self.now - *start < MARK * self.speed);
    }

    pub(crate) fn tick(&mut self, ctx: &Context, now: f64) {
        self.now = now;
        self.expire();
        if !self.moving.is_empty() || !self.marks.is_empty() {
            ctx.request_repaint();
        }
    }

    pub(super) fn step(&self, key: Key) -> Option<Step> {
        let journey = self.moving.get(&key)?;
        let progress = (self.now - journey.started) / (STEP * self.speed);
        let &[from, to] = journey.edges.get(progress as usize)?;
        Some(Step {
            from,
            to,
            fraction: progress.fract() as f32,
        })
    }

    pub(super) fn travelers(&self) -> impl Iterator<Item = (Key, UnitKind)> {
        self.moving.iter().map(|(&key, trip)| (key, trip.kind))
    }

    pub(super) fn marks(&self) -> impl Iterator<Item = (Hex, f32)> {
        self.marks.iter().map(|(&at, &start)| {
            let progress = (self.now - start) / (MARK * self.speed);
            (at, progress as f32)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn travel(owner: u32, columns: &[u16]) -> Travel {
        Travel {
            owner: ActorId(owner),
            unit: UnitId(2),
            kind: UnitKind::Warrior,
            path: columns
                .iter()
                .map(|&column| Hex { column, row: 4 })
                .collect(),
        }
    }

    #[test]
    fn simultaneous_units_and_a_gap_in_sight() {
        let ctx = Context::default();
        let mut motion = Motion::default();
        let foreign = (ActorId(2), UnitId(2));
        let own = (ActorId(1), UnitId(2));
        let paths = vec![travel(2, &[3, 4]), travel(2, &[6, 7])];
        motion.start(1.0, Speed::Normal, paths, &[]);
        motion.tick(&ctx, 1.1);
        motion.start(1.1, Speed::Normal, vec![travel(1, &[1, 2, 3])], &[]);
        let edge = |motion: &Motion, key| {
            motion
                .step(key)
                .map(|step| (step.from.column, step.to.column))
        };
        assert_eq!(edge(&motion, foreign), Some((3, 4)));
        motion.tick(&ctx, 1.25);
        assert_eq!(edge(&motion, foreign), Some((6, 7)));
        assert_eq!(edge(&motion, own), Some((1, 2)));
        motion.tick(&ctx, 1.45);
        assert_eq!(edge(&motion, foreign), None);
        assert_eq!(edge(&motion, own), Some((2, 3)));
    }
}
