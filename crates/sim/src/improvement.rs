use std::collections::BTreeSet;
use std::sync::Mutex;

use serde::{Deserialize, Deserializer, Serialize};

use crate::Hex;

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
        static NAMED: Mutex<BTreeSet<&'static str>> = Mutex::new(BTreeSet::new());
        let mut named = NAMED.lock().unwrap();
        if let Some(known) = named.get(id) {
            return Self(known);
        }
        let id: &'static str = Box::leak(id.into());
        named.insert(id);
        Self(id)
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
