use std::fmt;
use std::ops::{Add, Sub};

use serde::de::Error;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

const PARTS: u8 = 2;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Moves(u8);

impl Moves {
    pub const ZERO: Self = Self(0);
    pub const HALF: Self = Self(1);

    pub const fn whole(count: u8) -> Self {
        Self(count * PARTS)
    }

    pub fn most_steps(self) -> u8 {
        self.0
    }
}

impl Add for Moves {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self(self.0 + other.0)
    }
}

impl Sub for Moves {
    type Output = Self;

    fn sub(self, other: Self) -> Self {
        Self(self.0 - other.0)
    }
}

impl fmt::Display for Moves {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        match (self.0 / PARTS, self.0 % PARTS) {
            (whole, 0) => write!(formatter, "{whole}"),
            (0, _) => formatter.write_str("½"),
            (whole, _) => write!(formatter, "{whole}½"),
        }
    }
}

impl Serialize for Moves {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if self.0.is_multiple_of(PARTS) {
            serializer.serialize_u8(self.0 / PARTS)
        } else {
            serializer.serialize_f64(f64::from(self.0) / f64::from(PARTS))
        }
    }
}

impl<'de> Deserialize<'de> for Moves {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let count = f64::deserialize(deserializer)?;
        let parts = count * f64::from(PARTS);
        if parts.fract() != 0.0 || !(0.0..=f64::from(u8::MAX)).contains(&parts) {
            return Err(D::Error::custom(format!(
                "{count} is not a number of whole or half moves"
            )));
        }
        Ok(Self(parts as u8))
    }
}
