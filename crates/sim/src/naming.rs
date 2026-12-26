use crate::content::Civilization;
use crate::{CityId, fingerprint};

pub(crate) const SECOND_CHOICE: &str = "New ";

#[derive(Clone, Debug)]
pub(crate) struct Naming {
    pub(crate) civilization: String,
    cities: Vec<String>,
    share: usize,
    shares: usize,
}

impl Naming {
    pub(crate) fn new(
        seed: u64,
        id: &str,
        civilization: &Civilization,
        share: usize,
        shares: usize,
    ) -> Self {
        let mut cities = civilization.cities.clone();
        cities[1..].sort_by_cached_key(|name| (fingerprint(&(seed, id, name)), name.clone()));
        Self {
            civilization: id.to_owned(),
            cities,
            share,
            shares,
        }
    }

    pub(crate) fn city(&self, id: CityId) -> String {
        let founded_before = id.0 as usize - 1;
        let place = self.share + self.shares * founded_before;
        let name = &self.cities[place % self.cities.len()];
        match place / self.cities.len() {
            0 => name.clone(),
            1 => format!("{SECOND_CHOICE}{name}"),
            round => format!("{SECOND_CHOICE}{name} {round}"),
        }
    }
}
