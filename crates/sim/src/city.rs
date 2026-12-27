use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::celebration::Festivity;
use crate::definition::Rules;
use crate::hex::{Hex, MapSize};
use crate::treasury::Works;
use crate::{
    Census, Circumstances, Connection, Discontent, Effects, Happiness, Ledger, LedgerLine, MapView,
    Mood, Observation, Occasion, Output, ProductKind, Quantity, Refusal, Resource, Rulebook,
    Situation, Stocks, TileDefinition, UnitKind,
};

pub const WORK_RADIUS: u16 = 3;
pub const CITY_SPACING: u32 = 4;
pub const FOOD_PER_CITIZEN: i64 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct CityId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PopulationChange {
    Grew(u32),
    Starved(u32),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Blocked {
    pub product: String,
    pub reason: Refusal,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CityReport {
    pub city: CityId,
    #[serde(skip)]
    pub at: Hex,
    #[serde(skip)]
    pub population_change: Option<PopulationChange>,
    #[serde(skip)]
    pub blocked: Option<Blocked>,
    pub connection: Connection,
    #[serde(skip_serializing_if = "Stocks::is_empty")]
    pub resources: Stocks,
    pub ledger: Ledger,
    pub food_surplus: Quantity,
    pub food_stored: Quantity,
    pub population: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mood: Option<Mood>,
    pub production_added: Quantity,
    pub production_lost: Quantity,
    pub production_stored: Quantity,
    pub completed: Option<String>,
    pub claimed: Option<Hex>,
    pub culture_stored: Quantity,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub asks_for: Option<Resource>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub celebrates: Option<Resource>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CityView {
    pub city: CityId,
    pub name: String,
    pub at: Hex,
    pub population: u32,
    pub connection: Connection,
    #[serde(skip_serializing_if = "Stocks::is_empty")]
    pub resources: Stocks,
    pub output: Output,
    #[serde(skip)]
    pub full_output: Output,
    pub sources: Vec<LedgerLine>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mood: Option<Mood>,
    #[serde(skip_serializing_if = "Discontent::is_none")]
    pub discontent: Discontent,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wish: Option<Occasion>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub celebration: Option<Occasion>,
    #[serde(skip_serializing_if = "is_zero")]
    pub percent_faster: u32,
    pub food_surplus: Quantity,
    pub food_stored: Quantity,
    pub food_to_grow: Quantity,
    pub worked_tiles: Vec<Hex>,
    pub locked_tiles: Vec<Hex>,
    pub queue: Vec<String>,
    pub progress: BTreeMap<String, Quantity>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub invested: BTreeMap<String, Quantity>,
    pub production_overflow: Quantity,
    pub buildings: BTreeSet<String>,
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub closed: BTreeSet<String>,
    pub territory: BTreeSet<Hex>,
    pub culture_stored: Quantity,
    pub claim_cost: Quantity,
    pub purchase_cost: Quantity,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct City {
    pub(crate) id: CityId,
    pub(crate) at: Hex,
    pub(crate) name: String,
    pub(crate) territory: BTreeSet<Hex>,
    claims: u32,
    culture_stored: Quantity,
    population: u32,
    food_stored: Quantity,
    locked_tiles: Vec<Hex>,
    pub(crate) queue: Vec<String>,
    progress: BTreeMap<String, Quantity>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    invested: BTreeMap<String, Quantity>,
    production_overflow: Quantity,
    #[serde(default, skip_serializing_if = "Festivity::is_empty")]
    pub(crate) festivity: Festivity,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Prospect {
    pub without: CityView,
    pub with: CityView,
    pub free_workers: u32,
}

pub(crate) struct Account {
    pub(crate) ledger: Ledger,
    pub(crate) worked: Vec<Hex>,
    pub(crate) full_output: Output,
    pub(crate) mood: Option<Mood>,
    pub(crate) percent_faster: u32,
}

struct ProductionResult {
    added: Quantity,
    lost: Quantity,
    stored: Quantity,
    completed: Option<String>,
    blocked: Option<Blocked>,
}

fn is_zero(percent: &u32) -> bool {
    *percent == 0
}

fn unclaimed<'a>(
    tile: Hex,
    view: &MapView,
    mut owned: impl Iterator<Item = &'a BTreeSet<Hex>>,
) -> bool {
    let seen = view.tiles.get(&tile);
    seen.is_none_or(|seen| seen.foreign_owner.is_none())
        && !owned.any(|territory| territory.contains(&tile))
}

fn claimable<'a>(
    center: Hex,
    territory: &BTreeSet<Hex>,
    tile: Hex,
    view: &MapView,
    owned: impl Iterator<Item = &'a BTreeSet<Hex>>,
) -> bool {
    view.size.contains(tile)
        && center.distance(tile) <= u32::from(WORK_RADIUS)
        && unclaimed(tile, view, owned)
        && view.size.neighbors(tile).any(|at| territory.contains(&at))
}

pub(crate) fn first_land<'a>(
    center: Hex,
    view: &MapView,
    owned: impl Iterator<Item = &'a BTreeSet<Hex>> + Clone,
) -> BTreeSet<Hex> {
    let land = view.size.hexes_within(center, 1);
    land.filter(|&tile| unclaimed(tile, view, owned.clone()))
        .collect()
}

pub(crate) fn claim_cost(claims: u32) -> Quantity {
    Quantity::whole(8 + 4 * i64::from(claims))
}

pub(crate) fn purchase_cost(claims: u32) -> Quantity {
    Quantity::whole(16 + 4 * i64::from(claims))
}

pub(crate) fn check_purchase(
    tile: Hex,
    borders: bool,
    cost: Quantity,
    gold: Quantity,
) -> Result<Quantity, Refusal> {
    if !borders {
        Err(Refusal::NotOnBorder(tile))
    } else if gold < cost {
        Err(Refusal::InsufficientGold)
    } else {
        Ok(cost)
    }
}

fn lock_tile(
    tile: Hex,
    center: Hex,
    territory: &BTreeSet<Hex>,
    locked: &mut Vec<Hex>,
    population: u32,
    size: MapSize,
) -> Result<(), Refusal> {
    if !size.contains(tile) {
        return Err(Refusal::OffTheMap(tile));
    }
    if tile == center {
        return Err(Refusal::CityCenter);
    }
    let distance = tile.distance(center);
    if distance > u32::from(WORK_RADIUS) {
        return Err(Refusal::TooFarToWork { tile, distance });
    }
    if !territory.contains(&tile) {
        return Err(Refusal::NotWorkable(tile));
    }
    if locked.contains(&tile) {
        return Err(Refusal::AlreadyLocked(tile));
    }
    locked.push(tile);
    release_surplus(locked, population);
    Ok(())
}

fn release_tile(tile: Hex, locked: &mut Vec<Hex>) -> Result<(), Refusal> {
    let index = locked.iter().position(|&at| at == tile);
    locked.remove(index.ok_or(Refusal::NotLocked(tile))?);
    Ok(())
}

fn release_surplus(locked: &mut Vec<Hex>, population: u32) {
    let surplus = locked.len().saturating_sub(population as usize);
    locked.drain(..surplus);
}

fn ledger_of(
    book: &Rulebook,
    effects: &Effects,
    situation: Situation,
    worked: &[TileDefinition],
    queue: &[String],
) -> Ledger {
    converted(book, book.ledger(effects, situation, worked), queue)
}

fn converted(book: &Rulebook, ledger: Ledger, queue: &[String]) -> Ledger {
    match queue.first() {
        Some(product) => book.convert(ledger, product),
        None => ledger,
    }
}

impl Rulebook {
    pub fn lowered(&self, ledger: Ledger, queue: &[String], discontent: Discontent) -> Ledger {
        if discontent.yield_loss == 0 {
            return ledger;
        }
        let source = self.content.unhappiness.as_deref().unwrap_or_default();
        converted(self, ledger.lowered(source, discontent.yield_loss), queue)
    }
}

pub(crate) fn accounts(
    rules: &Rules,
    effects: &Effects,
    cities: &[City],
    connections: &[Connection],
    resources: &[Stocks],
    round: u32,
    census: Option<&Census>,
) -> (Vec<Account>, Option<Happiness>) {
    let book = &rules.book;
    let mut accounts: Vec<_> = cities
        .iter()
        .zip(connections)
        .map(|(city, connection)| city.account(rules, effects, connection.pays(), round))
        .collect();
    if !book.has_happiness(effects) {
        return (accounts, None);
    }
    let expected = book.expected(census, cities.len());
    for (index, account) in accounts.iter_mut().enumerate() {
        let about = Circumstances {
            situation: cities[index].situation(connections[index].pays(), round),
            is_capital: index == 0,
            is_isolated: connections[index].is_isolated(),
            output: account.full_output,
            luxuries: book.luxuries(&resources[index]).count() as u32,
        };
        account.mood = Some(book.mood(effects, &about, &resources[index], &expected));
    }
    let moods = accounts.iter().filter_map(|account| account.mood.as_ref());
    let happiness = Happiness::of(moods.map(Mood::tally), expected);
    let discontent = book.discontent(happiness.score);
    let accounts = cities.iter().zip(accounts).map(|(city, account)| Account {
        ledger: book.lowered(account.ledger, &city.queue, discontent),
        ..account
    });
    (accounts.collect(), Some(happiness))
}

fn food_eaten(population: u32) -> Quantity {
    Quantity::whole(FOOD_PER_CITIZEN * i64::from(population))
}

fn food_surplus(output: Output, population: u32) -> Quantity {
    output.food - food_eaten(population)
}

impl CityView {
    pub fn food_eaten(&self) -> Quantity {
        food_eaten(self.population)
    }

    pub fn growth_changes(&self) -> (Quantity, Quantity) {
        let surplus = self.output.food - self.food_eaten();
        let at_full_speed = Discontent::default().kept(surplus, self.percent_faster);
        (at_full_speed - surplus, at_full_speed - self.food_surplus)
    }

    pub fn situation(&self, round: u32) -> Situation {
        Situation {
            city: self.city,
            round,
            population: self.population,
            connected: self.connection.pays(),
            celebrating: self.celebration.is_some_and(|it| it.lasts(round)),
        }
    }

    pub fn turns_to_grow(&self) -> Option<i128> {
        self.food_stored
            .settlements_to(self.food_to_grow, self.food_surplus)
    }
}

impl Observation {
    pub fn turns_to_claim(&self, city: &CityView) -> Option<i128> {
        self.claimable(city).next()?;
        city.culture_stored
            .settlements_to(city.claim_cost, city.output.culture)
    }

    pub fn preview_purchase(&self, city: &CityView, tile: Hex) -> Result<Quantity, Refusal> {
        let borders = self.claimable(city).any(|at| at == tile);
        check_purchase(tile, borders, city.purchase_cost, self.gold)
    }

    pub fn preview_lock(
        &self,
        book: &Rulebook,
        city: &CityView,
        tile: Hex,
    ) -> Result<CityView, Refusal> {
        let mut locked = city.locked_tiles.clone();
        lock_tile(
            tile,
            city.at,
            &city.territory,
            &mut locked,
            city.population,
            self.map.size,
        )?;
        Ok(self.with_locks(book, city, locked))
    }

    pub fn preview_release(
        &self,
        book: &Rulebook,
        city: &CityView,
        tile: Hex,
    ) -> Result<CityView, Refusal> {
        let mut locked = city.locked_tiles.clone();
        release_tile(tile, &mut locked)?;
        Ok(self.with_locks(book, city, locked))
    }

    fn with_locks(&self, book: &Rulebook, city: &CityView, locked_tiles: Vec<Hex>) -> CityView {
        let city = CityView {
            locked_tiles,
            ..city.clone()
        };
        self.recounted(book, &self.effects, city)
    }

    pub fn preview_product(&self, book: &Rulebook, city: &CityView, id: &str) -> Option<Prospect> {
        let product = book.product(id)?;
        if book.obstacle(city, id).is_some() {
            return None;
        }
        let mut without = city.clone();
        let mut with = city.clone();
        let mut free_workers = 0;
        match product.kind {
            ProductKind::Building => {
                let content = book.content();
                let (effects, workers) = self
                    .effects
                    .with_building(content, id, city.city, self.round)?;
                with.buildings.insert(id.to_owned());
                with = self.recounted(book, &effects, with);
                free_workers = workers;
            }
            ProductKind::Unit(UnitKind::Settler) => {
                with.population -= 1;
                release_surplus(&mut with.locked_tiles, with.population);
                with = self.recounted(book, &self.effects, with);
            }
            ProductKind::Unit(_) => {}
            ProductKind::Process => {
                without.queue.clear();
                without = self.recounted(book, &self.effects, without);
                with.queue = vec![id.to_owned()];
                with = self.recounted(book, &self.effects, with);
            }
        }
        let stock = product.needs.and_then(|need| with.resources.get_mut(&need));
        if let Some(stock) = stock.filter(|stock| stock.spare > 0) {
            stock.used += 1;
            stock.spare -= 1;
        }
        Some(Prospect {
            without,
            with,
            free_workers,
        })
    }

    pub(crate) fn recounted(&self, book: &Rulebook, effects: &Effects, city: CityView) -> CityView {
        let mut recounted = self.all_recounted(book, effects, vec![city]);
        recounted.pop().expect("one city for each")
    }

    pub(crate) fn all_recounted(
        &self,
        book: &Rulebook,
        effects: &Effects,
        changed: Vec<CityView>,
    ) -> Vec<CityView> {
        let drafts = changed.into_iter().map(|city| {
            let land = city.territory.iter().filter(|&&at| at != city.at);
            let land = land.filter_map(|at| self.map.tiles.get(at));
            let land = land.map(|seen| seen.tile);
            let worked = assign_citizens(land, &city.locked_tiles, city.population);
            let situation = city.situation(self.next_settlement());
            let ledger = ledger_of(book, effects, situation, &worked, &city.queue);
            let city = CityView {
                full_output: ledger.total,
                percent_faster: effects.growth(&book.content, situation),
                food_to_grow: Quantity::whole(food_to_grow(city.population)),
                worked_tiles: worked.iter().map(|tile| tile.at).collect(),
                connection: city.connection.for_population(city.population),
                ..city
            };
            (city, ledger)
        });
        let (mut cities, ledgers): (Vec<_>, Vec<_>) = drafts.unzip();
        let happiness = self.moods_after(book, effects, &mut cities);
        let discontent = happiness.map(|it| book.discontent(it.score));
        let discontent = discontent.unwrap_or_default();
        let accounts = cities.into_iter().zip(ledgers);
        let settled = accounts.map(|(city, ledger)| {
            let ledger = book.lowered(ledger, &city.queue, discontent);
            let surplus = food_surplus(ledger.total, city.population);
            CityView {
                output: ledger.total,
                sources: ledger.lines,
                food_surplus: discontent.kept(surplus, city.percent_faster),
                discontent,
                ..city
            }
        });
        settled.collect()
    }

    fn moods_after(
        &self,
        book: &Rulebook,
        effects: &Effects,
        changed: &mut [CityView],
    ) -> Option<Happiness> {
        let usual = self.happiness?;
        let is_own = |city: &CityView| self.cities.iter().any(|own| own.city == city.city);
        let founded = changed.iter().filter(|city| !is_own(city)).count();
        let expected = book.expected(self.census.as_ref(), self.cities.len() + founded);
        let mood_of = |city: &CityView| {
            let is_capital = self.is_capital(city.city);
            let about = city.circumstances(book, self.next_settlement(), is_capital);
            book.mood(effects, &about, &city.resources, &expected)
        };
        for city in changed.iter_mut() {
            city.mood = Some(mood_of(city));
        }
        let is_changed = |city: &CityView| changed.iter().any(|other| other.city == city.city);
        let others = self.cities.iter().filter(|city| !is_changed(city));
        let others = others.map(|city| match &city.mood {
            Some(mood) if expected == usual.expected => mood.tally(),
            _ => mood_of(city).tally(),
        });
        let moods = changed.iter().filter_map(|city| city.mood.as_ref());
        Some(Happiness::of(
            moods.map(Mood::tally).chain(others),
            expected,
        ))
    }

    pub fn is_capital(&self, city: CityId) -> bool {
        self.cities
            .first()
            .is_none_or(|capital| capital.city == city)
    }

    pub fn claimable<'a>(&'a self, city: &'a CityView) -> impl Iterator<Item = Hex> + 'a {
        self.map
            .size
            .hexes_within(city.at, WORK_RADIUS)
            .filter(|&tile| {
                let owned = self.cities.iter().map(|city| &city.territory);
                claimable(city.at, &city.territory, tile, &self.map, owned)
            })
    }
}

impl City {
    pub(crate) fn new(id: CityId, name: String, at: Hex, view: &MapView, cities: &[City]) -> Self {
        let territory = first_land(at, view, cities.iter().map(|city| &city.territory));
        City {
            id,
            at,
            name,
            territory,
            claims: 0,
            culture_stored: Quantity::ZERO,
            population: 1,
            food_stored: Quantity::ZERO,
            locked_tiles: Vec::new(),
            queue: Vec::new(),
            progress: BTreeMap::new(),
            invested: BTreeMap::new(),
            production_overflow: Quantity::ZERO,
            festivity: Festivity::default(),
        }
    }

    pub(crate) fn with_population(self, population: u32) -> Self {
        Self { population, ..self }
    }

    pub(crate) fn population(&self) -> u32 {
        self.population
    }

    pub(crate) fn can_claim(&self, tile: Hex, view: &MapView, cities: &[City]) -> bool {
        let owned = cities.iter().map(|city| &city.territory);
        claimable(self.at, &self.territory, tile, view, owned)
    }

    fn claim_cost(&self) -> Quantity {
        claim_cost(self.claims)
    }

    pub(crate) fn purchase_cost(&self) -> Quantity {
        purchase_cost(self.claims)
    }

    pub(crate) fn receive_culture(&mut self, culture: Quantity) {
        self.culture_stored = self.culture_stored + culture;
    }

    pub(crate) fn receive_citizens(&mut self, count: u32) {
        self.population += count;
    }

    pub(crate) fn claim(&mut self, tile: Hex) {
        self.territory.insert(tile);
        self.claims += 1;
    }

    pub(crate) fn next_claim(
        &self,
        culture: Quantity,
        rules: &Rules,
        view: &MapView,
        cities: &[City],
    ) -> Option<Hex> {
        if self.culture_stored + culture < self.claim_cost() {
            return None;
        }
        rules
            .size
            .hexes_within(self.at, WORK_RADIUS)
            .filter(|&tile| self.can_claim(tile, view, cities))
            .min_by_key(|&tile| tile_rank(rules.book.with_deposit(rules.tile(tile))))
    }

    pub(crate) fn lock(&mut self, tile: Hex, size: MapSize) -> Result<(), Refusal> {
        lock_tile(
            tile,
            self.at,
            &self.territory,
            &mut self.locked_tiles,
            self.population,
            size,
        )
    }

    pub(crate) fn holds(&self, at: Hex) -> bool {
        self.at.distance(at) <= u32::from(WORK_RADIUS) && self.territory.contains(&at)
    }

    pub(crate) fn release(&mut self, tile: Hex) -> Result<(), Refusal> {
        release_tile(tile, &mut self.locked_tiles)
    }

    fn situation(&self, connected: bool, round: u32) -> Situation {
        Situation {
            city: self.id,
            round,
            population: self.population,
            connected,
            celebrating: self.festivity.lasts(round),
        }
    }

    pub(crate) fn account(
        &self,
        rules: &Rules,
        effects: &Effects,
        connected: bool,
        round: u32,
    ) -> Account {
        let land = self
            .territory
            .iter()
            .filter(|&&tile| tile != self.at)
            .map(|&tile| rules.tile(tile));
        let worked = assign_citizens(land, &self.locked_tiles, self.population);
        let situation = self.situation(connected, round);
        let ledger = ledger_of(&rules.book, effects, situation, &worked, &self.queue);
        Account {
            full_output: ledger.total,
            ledger,
            worked: worked.iter().map(|tile| tile.at).collect(),
            mood: None,
            percent_faster: effects.growth(&rules.book.content, situation),
        }
    }

    pub(crate) fn settle(
        &mut self,
        connection: Connection,
        account: Account,
        rules: &Rules,
        claimed: Option<Hex>,
        resources: Stocks,
        discontent: Discontent,
    ) -> CityReport {
        let Account {
            ledger,
            mood,
            percent_faster,
            ..
        } = account;
        let food_surplus = food_surplus(ledger.total, self.population);
        let food_surplus = discontent.kept(food_surplus, percent_faster);
        let population_change = self.feed(food_surplus);
        let production = ledger.total.production;
        let production = self.produce(production, &rules.book, &resources, discontent);
        self.culture_stored = self.culture_stored + ledger.total.culture;
        if let Some(tile) = claimed {
            self.culture_stored = self.culture_stored - self.claim_cost();
            self.claim(tile);
        }
        CityReport {
            city: self.id,
            at: self.at,
            population_change,
            blocked: production.blocked,
            claimed,
            culture_stored: self.culture_stored,
            connection,
            resources,
            ledger,
            food_surplus,
            food_stored: self.food_stored,
            population: self.population,
            mood,
            production_added: production.added,
            production_lost: production.lost,
            production_stored: production.stored,
            completed: production.completed,
            asks_for: None,
            celebrates: None,
        }
    }

    pub(crate) fn view(
        &self,
        effects: &Effects,
        account: Account,
        connection: Connection,
        resources: Stocks,
        discontent: Discontent,
    ) -> CityView {
        let Account {
            ledger,
            worked,
            full_output,
            mood,
            percent_faster,
        } = account;
        let surplus = food_surplus(ledger.total, self.population);
        CityView {
            city: self.id,
            name: self.name.clone(),
            at: self.at,
            population: self.population,
            connection,
            resources,
            output: ledger.total,
            full_output,
            sources: ledger.lines,
            mood,
            discontent,
            wish: self.festivity.wish,
            celebration: self.festivity.celebration,
            percent_faster,
            food_surplus: discontent.kept(surplus, percent_faster),
            food_stored: self.food_stored,
            food_to_grow: Quantity::whole(food_to_grow(self.population)),
            worked_tiles: worked,
            locked_tiles: self.locked_tiles.clone(),
            queue: self.queue.clone(),
            progress: self.progress.clone(),
            invested: self.invested.clone(),
            production_overflow: self.production_overflow,
            buildings: effects.buildings(self.id).clone(),
            closed: effects.closed(self.id).clone(),
            territory: self.territory.clone(),
            culture_stored: self.culture_stored,
            claim_cost: self.claim_cost(),
            purchase_cost: self.purchase_cost(),
        }
    }

    fn feed(&mut self, surplus: Quantity) -> Option<PopulationChange> {
        let balance = self.food_stored + surplus;
        let cost = Quantity::whole(food_to_grow(self.population));
        if balance >= cost {
            self.population += 1;
            self.food_stored = balance - cost;
            Some(PopulationChange::Grew(self.population))
        } else if balance >= Quantity::ZERO {
            self.food_stored = balance;
            None
        } else {
            self.food_stored = Quantity::ZERO;
            let previous = self.population;
            self.population = (self.population - 1).max(1);
            self.release_surplus_locks();
            (self.population < previous).then_some(PopulationChange::Starved(self.population))
        }
    }

    fn release_surplus_locks(&mut self) {
        release_surplus(&mut self.locked_tiles, self.population);
    }

    pub(crate) fn send_off(&mut self, product: ProductKind) {
        if product == ProductKind::Unit(UnitKind::Settler) {
            self.population -= 1;
            self.release_surplus_locks();
        }
    }

    pub(crate) fn works(&self) -> Works<'_> {
        Works {
            queue: &self.queue,
            progress: &self.progress,
            left_over: self.production_overflow,
            invested: &self.invested,
        }
    }

    pub(crate) fn invest(&mut self, building: String, saved: Quantity) {
        self.invested.insert(building, saved);
    }

    pub(crate) fn check_investments(
        &self,
        book: &Rulebook,
        effects: &Effects,
    ) -> Result<(), String> {
        let built = effects.buildings(self.id);
        self.invested
            .iter()
            .try_for_each(|(id, &saved)| book.check_investment(id, saved, built.contains(id)))
    }

    fn produce(
        &mut self,
        production: Quantity,
        book: &Rulebook,
        resources: &Stocks,
        discontent: Discontent,
    ) -> ProductionResult {
        let first = self.queue.first().and_then(|id| book.product(id));
        let blocked = first.and_then(|product| {
            Some(Blocked {
                product: product.id.to_owned(),
                reason: Rulebook::stops_work(&product, self.population, resources)?,
            })
        });
        let Some(product) = first.filter(|_| blocked.is_none()) else {
            return ProductionResult {
                added: Quantity::ZERO,
                lost: production,
                stored: self.production_overflow,
                completed: None,
                blocked,
            };
        };

        let saved = self.invested.get(product.id).copied().unwrap_or_default();
        let Some(cost) = product.cost.map(|cost| cost - saved) else {
            return ProductionResult {
                added: Quantity::ZERO,
                lost: Quantity::ZERO,
                stored: self.production_overflow,
                completed: None,
                blocked: None,
            };
        };

        let production = discontent.on_work(production, product.kind);
        let overflow = std::mem::take(&mut self.production_overflow);
        let progress = self.progress.entry(product.id.to_owned()).or_default();
        *progress = *progress + overflow + production;
        let progress = *progress;
        if progress < cost {
            return ProductionResult {
                added: production,
                lost: Quantity::ZERO,
                stored: progress,
                completed: None,
                blocked: None,
            };
        }

        let item = self.queue.remove(0);
        self.progress.remove(&item);
        self.invested.remove(&item);
        self.send_off(product.kind);
        self.production_overflow = progress - cost;
        ProductionResult {
            added: production,
            lost: Quantity::ZERO,
            stored: self.production_overflow,
            completed: Some(item),
            blocked: None,
        }
    }
}

pub(crate) fn assign_citizens(
    land: impl IntoIterator<Item = TileDefinition>,
    locked: &[Hex],
    population: u32,
) -> Vec<TileDefinition> {
    let mut land: Vec<_> = land.into_iter().collect();
    land.sort_by_cached_key(|&tile| {
        let lock = locked.iter().position(|&at| at == tile.at);
        (lock.is_none(), lock, tile_rank(tile))
    });
    land.truncate(population as usize);
    land
}

fn tile_rank(tile: TileDefinition) -> (Reverse<(u64, u32, u32)>, Hex) {
    let y = tile.yields;
    let total = [y.food, y.production, y.gold, y.science, y.culture]
        .into_iter()
        .map(u64::from)
        .sum();
    (Reverse((total, y.food, y.production)), tile.at)
}

fn food_to_grow(population: u32) -> i64 {
    let beyond_first = i64::from(population) - 1;
    12 + 8 * beyond_first + beyond_first * beyond_first
}

#[cfg(test)]
mod tests {
    use super::food_to_grow;

    #[test]
    fn growth_costs_match_the_published_sizes() {
        assert_eq!(
            [1, 2, 3, 4, 5, 10, 20].map(food_to_grow),
            [12, 21, 32, 45, 60, 165, 525]
        );
    }
}
