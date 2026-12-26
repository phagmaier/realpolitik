use serde::{Deserialize, Deserializer, Serialize};

use crate::Hex;
use crate::interned::interned;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct Improvement(&'static str);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Improved {
    pub at: Hex,
    pub improvement: Improvement,
}

impl Improvement {
    pub fn named(id: &str) -> Self {
        Self(interned(id))
    }

    pub fn id(self) -> &'static str {
        self.0
    }
}

impl<'de> Deserialize<'de> for Improvement {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        String::deserialize(deserializer).map(|id| Self::named(&id))
    }
}
