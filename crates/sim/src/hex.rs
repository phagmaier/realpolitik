use std::fmt;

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

impl fmt::Display for Hex {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        write!(formatter, "column {}, row {}", self.column, self.row)
    }
}
