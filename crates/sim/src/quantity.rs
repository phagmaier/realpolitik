use std::ops::{Add, Sub};

use serde::{Deserialize, Deserializer, Serialize, Serializer};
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

    pub(crate) fn settlements_to(self, goal: Self, rate: Self) -> Option<i128> {
        if self + rate >= goal {
            Some(1)
        } else if rate <= Self::ZERO {
            None
        } else {
            Some((goal.0 - self.0 + rate.0 - 1) / rate.0)
        }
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

impl<'de> Deserialize<'de> for Quantity {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = <&RawValue>::deserialize(deserializer)?;
        let value = raw.get();
        let invalid = || serde::de::Error::custom("expected an exact quantity in hundredths");
        let (units, fraction) = value.split_once('.').unwrap_or((value, "00"));
        if fraction.len() != 2 || !fraction.bytes().all(|c| c.is_ascii_digit()) {
            return Err(invalid());
        }
        let cents = fraction.parse::<i128>().map_err(|_| invalid())?;
        let signed = if units.starts_with('-') {
            -cents
        } else {
            cents
        };
        units
            .parse::<i128>()
            .ok()
            .and_then(|n| n.checked_mul(100))
            .and_then(|n| n.checked_add(signed))
            .map(Self)
            .ok_or_else(invalid)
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
