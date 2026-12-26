use std::fmt;
use std::num::NonZeroU16;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Hex {
    pub column: u16,
    pub row: u16,
}

impl Hex {
    pub fn distance(self, other: Hex) -> u32 {
        let (q, r) = self.axial();
        let (other_q, other_r) = other.axial();
        let (dq, dr) = (q - other_q, r - other_r);
        dq.unsigned_abs()
            .max(dr.unsigned_abs())
            .max((dq + dr).unsigned_abs())
    }

    fn axial(self) -> (i32, i32) {
        let (column, row) = (i32::from(self.column), i32::from(self.row));
        (column - row / 2, row)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MapSize {
    pub columns: NonZeroU16,
    pub rows: NonZeroU16,
}

impl MapSize {
    pub fn contains(self, hex: Hex) -> bool {
        hex.column < self.columns.get() && hex.row < self.rows.get()
    }

    pub fn hexes_within(self, center: Hex, radius: u16) -> impl Iterator<Item = Hex> {
        let span = |middle: u16, limit: NonZeroU16| {
            middle.saturating_sub(radius)..=middle.saturating_add(radius).min(limit.get() - 1)
        };
        let rows = span(center.row, self.rows);
        span(center.column, self.columns)
            .flat_map(move |column| rows.clone().map(move |row| Hex { column, row }))
            .filter(move |hex| hex.distance(center) <= u32::from(radius))
    }

    pub fn neighbors(self, center: Hex) -> impl Iterator<Item = Hex> {
        let Hex { column, row } = center;
        let west = column.wrapping_sub(1);
        let east = column.saturating_add(1);
        let north = row.wrapping_sub(1);
        let south = row.saturating_add(1);
        let adjacent = if row.is_multiple_of(2) {
            [
                (west, north),
                (west, row),
                (west, south),
                (column, north),
                (column, south),
                (east, row),
            ]
        } else {
            [
                (west, row),
                (column, north),
                (column, south),
                (east, north),
                (east, row),
                (east, south),
            ]
        };
        adjacent
            .into_iter()
            .map(|(column, row)| Hex { column, row })
            .filter(move |&at| self.contains(at))
    }
}

impl fmt::Display for Hex {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        write!(formatter, "column {}, row {}", self.column, self.row)
    }
}
