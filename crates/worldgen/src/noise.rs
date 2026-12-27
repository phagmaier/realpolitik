use sim::{Hex, fingerprint};

const VERSION: u32 = 1;
pub(crate) const HEX_WIDTH: i64 = 1000;
const ROW_HEIGHT: i64 = 866;
const FRACTION: i64 = 1024;
pub(crate) const PEAK: i64 = 1000;

#[derive(Clone, Copy)]
pub(crate) struct Streams {
    pub(crate) seed: u64,
    pub(crate) attempt: u32,
}

fn position(hex: Hex) -> (i64, i64) {
    let (column, row) = (i64::from(hex.column), i64::from(hex.row));
    (
        column * HEX_WIDTH + row % 2 * HEX_WIDTH / 2,
        row * ROW_HEIGHT,
    )
}

pub(crate) fn straight_distance(from: Hex, to: Hex) -> i64 {
    let ((x, y), (to_x, to_y)) = (position(from), position(to));
    ((x - to_x).pow(2) + (y - to_y).pow(2)).isqrt()
}

impl Streams {
    fn key(self, purpose: &str) -> u64 {
        fingerprint(&(VERSION, self.seed, self.attempt, purpose))
    }

    pub(crate) fn dice(self, purpose: &str) -> Dice {
        Dice(self.key(purpose))
    }

    pub(crate) fn noise(self, purpose: &str) -> Noise {
        Noise(self.key(purpose))
    }
}

fn mixed(value: u64) -> u64 {
    let mut mixed = value.wrapping_add(0x9e3779b97f4a7c15);
    mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d049bb133111eb);
    mixed ^ (mixed >> 31)
}

pub(crate) struct Dice(u64);

impl Dice {
    pub(crate) fn roll(&mut self, sides: usize) -> usize {
        self.0 = mixed(self.0);
        (self.0 % sides as u64) as usize
    }

    pub(crate) fn shuffle<T>(&mut self, items: &mut [T]) {
        for last in (1..items.len()).rev() {
            items.swap(last, self.roll(last + 1));
        }
    }
}

pub(crate) struct Noise(u64);

impl Noise {
    pub(crate) fn at(&self, hex: Hex, width: i64, layers: u32) -> i64 {
        let weights = (1 << layers) - 1;
        let total: i64 = (0..layers)
            .map(|layer| {
                self.layer(hex, (width * HEX_WIDTH) >> layer, layer) << (layers - 1 - layer)
            })
            .sum();
        total / weights
    }

    fn layer(&self, hex: Hex, width: i64, layer: u32) -> i64 {
        let (x, y) = position(hex);
        let (left, top) = (x / width, y / width);
        let across = eased(x % width * FRACTION / width);
        let down = eased(y % width * FRACTION / width);
        let corner = |x: i64, y: i64| {
            let cell = (u64::from(layer) << 48) | ((x as u64) << 24) | y as u64;
            (mixed(self.0 ^ mixed(cell)) % (PEAK as u64 + 1)) as i64
        };
        let above = between(corner(left, top), corner(left + 1, top), across);
        let below = between(corner(left, top + 1), corner(left + 1, top + 1), across);
        between(above, below, down)
    }
}

fn eased(fraction: i64) -> i64 {
    fraction * fraction * (3 * FRACTION - 2 * fraction) / (FRACTION * FRACTION)
}

fn between(from: i64, to: i64, fraction: i64) -> i64 {
    from + (to - from) * fraction / FRACTION
}
