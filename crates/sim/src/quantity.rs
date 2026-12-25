use std::ops::{Add, Sub};

use serde::{Serialize, Serializer};
use serde_json::value::RawValue;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Quantity(pub(crate) i128);

impl Quantity {
    pub(crate) const ZERO: Self = Self(0);

    pub(crate) fn whole(units: i64) -> Self {
        Self(i128::from(units) * 100)
    }

    pub fn hundredths(self) -> i128 {
        self.0
    }
}

impl Add for Quantity {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self(self.0 + other.0)
    }
}

impl Sub for Quantity {
    type Output = Self;

    fn sub(self, other: Self) -> Self {
        Self(self.0 - other.0)
    }
}

impl Serialize for Quantity {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if self.0 % 100 == 0 {
            serializer.serialize_i128(self.0 / 100)
        } else {
            let sign = if self.0 < 0 { "-" } else { "" };
            let magnitude = self.0.unsigned_abs();
            let decimal = format!("{sign}{}.{:02}", magnitude / 100, magnitude % 100);
            RawValue::from_string(decimal)
                .map_err(serde::ser::Error::custom)?
                .serialize(serializer)
        }
    }
}
