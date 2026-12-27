#[allow(dead_code)]
#[path = "../first_cities/measure.rs"]
mod measure;
#[allow(dead_code)]
#[path = "../cities/names.rs"]
mod names;
mod real_window;
#[allow(dead_code)]
#[path = "../first_cities/table.rs"]
mod table;
#[allow(dead_code)]
#[path = "../first_cities/window.rs"]
mod window;

use std::collections::BTreeSet;
use std::fs;
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;

use desktop::{SHIPPED_RULES, Selection};
use eframe::egui::{Color32, Key, Rect, Shape, Vec2, vec2};
use names::edited;
use rivals::{Memory, Turn};
use serde_json::{Value, json};
use session::Session;
use sim::{
    ActorId, CITY_SPACING, CityId, CityView, Hex, Observation, Order, Refusal, ResourceKind, Unit,
    UnitId, UnitKind, WORK_RADIUS, WorldDefinition,
};
use table::{Hands, RULES, Table, fresh_folder};
use window::Gesture;

const OPENING: &str = include_str!("../../../../scenarios/rival.json");
const HUMAN: ActorId = ActorId(1);
const PASS: &str = include_str!("../../../../scenarios/closed-pass.json");
const LAPTOP: Vec2 = vec2(1128.0, 752.0);
const MONITOR: Vec2 = vec2(1920.0, 1080.0);
const KEYS_FROM_LARGEST_TO_SMALLEST: usize = 9;
const GROWN: u32 = 5;
const PAPER: Color32 = Color32::from_rgb(0xf0, 0xf2, 0xea);
const OWN: Color32 = Color32::from_rgb(0x1d, 0x4f, 0x91);

const fn hex(column: u16, row: u16) -> Hex {
    Hex { column, row }
}

static COPIES: AtomicU32 = AtomicU32::new(0);

fn copy_name() -> String {
    format!("sites-copy-{}", COPIES.fetch_add(1, Ordering::Relaxed))
}

struct Game {
    name: String,
    rules: &'static str,
    session: Session,
}

fn played(name: &str, rules: &'static str, mut session: Session, round: u32) -> Game {
    let book = session.world().rulebook().clone();
    let mut memory = Memory::default();
    while session.world().round() < round {
        let mut turn = Turn::new(&mut memory);
        loop {
            let decision = turn.next(&session.world().observe(), &book);
            session.play(HUMAN, &decision.order).unwrap();
            if decision.order == Order::EndTurn {
                break;
            }
        }
    }
    Game {
        name: format!("{name}-{round}"),
        rules,
        session,
    }
}

fn opening_at(round: u32) -> Game {
    let scenario: Value = serde_json::from_str(OPENING).unwrap();
    let world: WorldDefinition = serde_json::from_value(scenario["world"].clone()).unwrap();
    played("opening", RULES, Session::new(world, RULES).unwrap(), round)
}

fn campaign_at(seed: u64, round: u32) -> Game {
    let session = Session::campaign(SHIPPED_RULES, seed).unwrap();
    played(&format!("campaign-{seed}"), SHIPPED_RULES, session, round)
}

impl Game {
    fn seen(&self) -> Observation {
        self.session.world().observe()
    }

    fn with_settler_at(&self, at: Hex) -> Option<Self> {
        let seen = self.seen();
        let order = [UnitKind::Settler, UnitKind::Warrior, UnitKind::Scout];
        let mut kinds = order.iter();
        let unit = kinds.find_map(|&kind| seen.map.units.iter().find(|unit| unit.kind == kind))?;
        let mut others = seen.map.units.iter().filter(|other| other.id != unit.id);
        if others.any(|other| other.at == at && other.kind.same_slot(UnitKind::Settler)) {
            return None;
        }
        let written = serde_json::to_string(unit).unwrap();
        let mut settler = *unit;
        settler.kind = UnitKind::Settler;
        settler.at = at;
        settler.movement = UnitKind::Settler.allowance();
        let settler = serde_json::to_string(&settler).unwrap();
        let session = edited(&self.session, self.rules, &copy_name(), |payload| {
            assert!(payload.contains(&written), "{written}");
            *payload = payload.replacen(&written, &settler, 1);
        });
        Some(Self {
            name: format!("{}-{}-{}", self.name, at.column, at.row),
            rules: self.rules,
            session: session.ok()?,
        })
    }

    fn found(&self) -> Result<Self, Refusal> {
        let seen = self.seen();
        let mut units = seen.map.units.iter();
        let settler = units
            .find(|unit| unit.kind == UnitKind::Settler)
            .unwrap()
            .id;
        let mut copy = edited(&self.session, self.rules, &copy_name(), |_| {}).unwrap();
        copy.play(HUMAN, &Order::FoundCity { settler })?;
        Ok(Self {
            name: self.name.clone(),
            rules: self.rules,
            session: copy,
        })
    }

    fn grown(&self) -> Self {
        let seen = self.seen();
        let city = seen.cities.last().unwrap();
        let territory = serde_json::to_string(&city.territory).unwrap();
        let all = serde_json::to_string(&land_it_could_claim(&seen, city)).unwrap();
        let session = edited(&self.session, self.rules, &copy_name(), |payload| {
            let before = format!("\"territory\":{territory},\"claims\":0,");
            let after = format!("\"territory\":{all},\"claims\":0,");
            assert!(payload.contains(&before));
            let start = payload.find(&before).unwrap();
            let (head, tail) = payload.split_at(start);
            let tail = tail.replacen(&before, &after, 1).replacen(
                "\"population\":1,",
                &format!("\"population\":{GROWN},"),
                1,
            );
            *payload = head.to_owned() + &tail;
        });
        Self {
            name: self.name.clone(),
            rules: self.rules,
            session: session.unwrap(),
        }
    }
}

fn owned_by_others(seen: &Observation, city: Option<CityId>, at: Hex) -> bool {
    let foreign = seen.map.tiles.get(&at);
    let mut own = seen.cities.iter().filter(|other| Some(other.city) != city);
    foreign.is_some_and(|seen| seen.foreign_owner.is_some())
        || own.any(|other| other.territory.contains(&at))
}

fn land_it_could_claim(seen: &Observation, city: &CityView) -> BTreeSet<Hex> {
    let mut land = city.territory.clone();
    loop {
        let before = land.len();
        let reached = land.iter().flat_map(|&at| seen.map.size.neighbors(at));
        let more = reached.filter(|&at| {
            at.distance(city.at) <= u32::from(WORK_RADIUS)
                && !owned_by_others(seen, Some(city.city), at)
        });
        let more: Vec<_> = more.collect();
        land.extend(more);
        if land.len() == before {
            return land;
        }
    }
}

fn nameless(city: &CityView) -> CityView {
    CityView {
        name: String::new(),
        ..city.clone()
    }
}

fn within_reach(seen: &Observation, at: Hex) -> impl Iterator<Item = Hex> {
    seen.map.size.hexes_within(at, WORK_RADIUS)
}

fn knew_it_all(far: &Observation, after: &Observation, at: Hex) -> bool {
    let known = |seen: &Observation, at: &Hex| {
        let seen = seen.map.tiles.get(at)?;
        Some((seen.tile, seen.foreign_owner, seen.foreign_city.clone()))
    };
    let mut land = within_reach(far, at).filter(|&tile| tile != at);
    land.all(|tile| known(far, &tile).is_some() && known(far, &tile) == known(after, &tile))
}

fn sample(game: &Game, most: usize) -> Vec<Hex> {
    let seen = game.seen();
    let open: Vec<_> = seen
        .map
        .tiles
        .keys()
        .copied()
        .filter(|&at| seen.bars_founding(at).is_none())
        .collect();
    let step = open.len().div_ceil(most).max(1);
    open.into_iter().step_by(step).collect()
}

fn sees_every_road_already(there: &Observation, after: &Observation, at: Hex) -> bool {
    let road = |seen: &Observation, at| seen.map.tiles.get(&at).and_then(|seen| seen.tile.road);
    let mut land = within_reach(there, at).filter(|&tile| tile != at);
    land.all(|tile| road(there, tile) == road(after, tile))
}

#[derive(Default)]
struct Compared {
    beside_the_settler: usize,
    from_afar: usize,
    barred: usize,
    joined: usize,
}

fn compare_with_founding(game: &Game) -> Compared {
    let far = game.seen();
    let book = game.session.world().rulebook();
    let mut compared = Compared::default();
    for at in sample(game, 40) {
        let Some(standing) = game.with_settler_at(at) else {
            continue;
        };
        let there = standing.seen();
        let context = format!("{} at {at}", game.name);
        if there.map.blocked_sites.contains(&at) {
            assert_eq!(standing.found().err(), Some(Refusal::TooClose), "{context}");
            compared.barred += 1;
            continue;
        }
        let founded = standing.found().unwrap();
        let after = founded.seen();
        let city = nameless(after.cities.last().unwrap());
        if sees_every_road_already(&there, &after, at) {
            let forecast = there.preview_founding(book, at, &[]).unwrap();
            assert_eq!(forecast, city, "{context}");
            compared.beside_the_settler += 1;
        }
        compared.joined += usize::from(city.connection.pays());
        if knew_it_all(&far, &after, at) {
            let forecast = far.preview_founding(book, at, &[]).unwrap();
            assert_eq!(forecast.output, city.output, "{context}");
            assert_eq!(forecast.territory, city.territory, "{context}");
            let grown = founded.grown().seen();
            let grown = nameless(grown.cities.last().unwrap());
            let forecast = far.preview_grown(book, &forecast, GROWN);
            assert_eq!(forecast.territory, grown.territory, "{context}");
            assert_eq!(forecast.output, grown.output, "{context}");
            assert_eq!(forecast.food_surplus, grown.food_surplus, "{context}");
            compared.from_afar += 1;
        }
    }
    compared
}

#[test]
fn a_forecast_is_what_founding_there_gives() {
    let games = [
        || opening_at(1),
        || opening_at(12),
        || opening_at(30),
        || campaign_at(1, 30),
        || campaign_at(2, 45),
        || campaign_at(3, 60),
    ];
    let all = thread::scope(|scope| {
        let workers = games.map(|game| scope.spawn(move || compare_with_founding(&game())));
        workers.map(|worker| worker.join().unwrap())
    });
    let sum = |count: fn(&Compared) -> usize| all.iter().map(count).sum::<usize>();
    let beside = sum(|it| it.beside_the_settler);
    let from_afar = sum(|it| it.from_afar);
    let (barred, joined) = (sum(|it| it.barred), sum(|it| it.joined));
    println!(
        "{beside} beside the settler, {from_afar} from afar, {barred} barred, {joined} joined"
    );
    assert!(beside > 100 && from_afar > 50);
}

fn seated(name: &str, game: &Game, size: Vec2) -> Table {
    let folder = fresh_folder(name);
    fs::create_dir_all(&folder).unwrap();
    let quicksave = folder.join("quicksave.json");
    game.session.save(&quicksave).unwrap();
    let mut table = Table::open_under(game.rules, folder, size);
    table.key(Key::F9);
    assert_eq!(table.app().view().observation, game.seen());
    table
}

fn settler_of(game: &Game) -> Unit {
    let seen = game.seen();
    let mut units = seen.map.units.iter();
    *units.find(|unit| unit.kind == UnitKind::Settler).unwrap()
}

fn with_the_settler(name: &str, game: &Game, size: Vec2) -> Table {
    let mut table = seated(name, game, size);
    let settler = settler_of(game);
    let chosen = Selection::Unit(settler.id);
    table.select(Hands::Keyboard, settler.at, chosen);
    table
}

fn mark_reach(table: &Table) -> f32 {
    (table.app().projection().radius * 0.324).max(6.5)
}

fn marks(table: &Table) -> Vec<(Hex, Rect)> {
    let place = table.app().projection();
    let size = table.app().view().observation.map.size;
    let reach = mark_reach(table);
    let shapes = table.shapes().into_iter();
    let circles = shapes.filter_map(|(shape, clip)| match shape {
        Shape::Circle(circle) if clip == place.area => Some(circle),
        _ => None,
    });
    let marks = circles.filter(|circle| {
        (circle.radius - reach).abs() < 0.01 && (circle.fill, circle.stroke.color) == (PAPER, OWN)
    });
    let mut marks: Vec<_> = marks
        .map(|circle| {
            let rect = Rect::from_center_size(circle.center, Vec2::splat(2.0 * reach));
            (place.hex_at(circle.center, size).unwrap(), rect)
        })
        .collect();
    marks.sort_by_key(|&(at, _)| at);
    marks
}

fn marked(table: &Table) -> Vec<Hex> {
    marks(table).into_iter().map(|(at, _)| at).collect()
}

fn is_reason(text: &str) -> bool {
    let mut signs = ["+ ", "− ", "? "].iter();
    signs.any(|sign| text.starts_with(sign))
}

fn reasons(table: &Table) -> Vec<String> {
    let texts = table.texts().into_iter().map(|(text, _)| text);
    texts.filter(|text| is_reason(text)).collect()
}

fn figures(table: &Table, when: &str) -> Vec<String> {
    let texts = table.texts().into_iter().map(|(text, _)| text);
    let mut rest = texts.skip_while(|text| text != when);
    assert!(rest.next().is_some(), "{when}");
    let is_figure = |text: &String| text.starts_with(['+', '−']) && !is_reason(text);
    rest.take_while(is_figure).collect()
}

fn stay_inside_the_panel(table: &Table) {
    let map = table.app().projection().area;
    let edge = table.harness.ctx.content_rect().right() - 11.5;
    let texts = table.texts().into_iter();
    let panel = texts.filter(|(_, rect)| rect.left() > map.right() && rect.top() > map.top());
    for (text, rect) in panel {
        assert!(rect.right() <= edge, "{text} at {rect}");
    }
}

fn country(tiles: Value, more: Value) -> Game {
    let mut world = json!({
        "map": {"columns": 18, "rows": 7, "tiles": tiles},
        "city_center": {"food": 3, "production": 2, "gold": 1}, "buildings": [],
        "sources": ["stone_cutting"],
        "rivals": [{"actor": 2}],
        "settler": {"id": 1, "at": hex(8, 3)},
        "cities": [{"owner": 1, "at": hex(2, 3)}]
    });
    for (field, value) in more.as_object().unwrap() {
        world[field] = value.clone();
    }
    let world = serde_json::from_value(world).unwrap();
    Game {
        name: "country".into(),
        rules: RULES,
        session: Session::new(world, RULES).unwrap(),
    }
}

fn scout(id: u32, at: Hex) -> Value {
    json!({"owner": 1, "id": id, "kind": "scout", "at": at})
}

fn city(owner: u32, at: Hex) -> Value {
    json!({"owner": owner, "at": at})
}

fn own_city(game: &Game) -> String {
    game.seen().cities[0].name.clone()
}

fn point(table: &mut Table, hands: Hands, at: Hex) {
    match hands {
        Hands::Keyboard => table.point(hands, at),
        Hands::Pointer => {
            table.bring_into_view(at);
            let at = table.app().projection().center_of(at);
            table.gesture(Gesture::Point(at));
            table.settle();
        }
    }
}

fn says(table: &mut Table, at: Hex) -> Vec<String> {
    point(table, Hands::Keyboard, at);
    let by_keyboard = reasons(table);
    point(table, Hands::Pointer, at);
    assert_eq!(reasons(table), by_keyboard, "{at}");
    let corner = table.harness.ctx.content_rect().max;
    table.gesture(Gesture::Point(corner - vec2(2.0, 2.0)));
    table.settle();
    by_keyboard
}

fn rich_land() -> Value {
    json!([
        {"at": hex(7, 3), "yields": {"food": 2}, "resource": "wheat"},
        {"at": hex(8, 2), "terrain": "hill", "yields": {"production": 2}, "resource": "iron"},
        {"at": hex(9, 3), "yields": {"food": 3}},
        {"at": hex(9, 4), "terrain": "hill", "yields": {"production": 1}, "resource": "silver"}
    ])
}

#[test]
fn a_site_lists_what_speaks_for_and_against_it_and_what_is_unknown() {
    let units = json!([scout(2, hex(11, 3)), scout(3, hex(6, 1))]);
    let cities = json!([city(1, hex(2, 3)), city(2, hex(14, 3))]);
    let game = country(rich_land(), json!({"cities": cities, "units": units}));
    let home = own_city(&game);
    let mut table = with_the_settler("reasons", &game, LAPTOP);
    let rival = table.app().view().name_of(ActorId(2)).to_owned();
    assert_eq!(
        says(&mut table, hex(6, 3)),
        [
            "+ In reach: iron, new silver, wheat".to_owned(),
            format!(
                "− {home} is 4 hexes away: of 36 hexes in reach, 1 taken and 8 shared with other cities"
            ),
            format!("− To join {home}: 3 more hexes of road, about 9 turns for one worker"),
            "? Of 36 hexes in reach, 10 unexplored".to_owned(),
        ]
    );
    point(&mut table, Hands::Keyboard, hex(6, 3));
    assert_eq!(
        figures(&table, "At first"),
        ["+3 food", "+2 production", "+1 gold"]
    );
    assert_eq!(
        figures(&table, "With 5 citizens"),
        ["−2 food", "+5 production", "+1 gold"]
    );
    point(&mut table, Hands::Keyboard, hex(8, 3));
    assert_eq!(
        figures(&table, "At first"),
        ["+4 food", "+2 production", "+1 gold"]
    );
    assert_eq!(
        figures(&table, "With 5 citizens"),
        ["−2 food", "+5 production", "+1 gold"]
    );
    let doubt = format!("? {rival} holds land nearby. A city you have not seen may be too close");
    assert!(says(&mut table, hex(11, 3)).contains(&doubt));
    assert!(!says(&mut table, hex(8, 3)).contains(&doubt));

    for (at, why) in [
        (
            hex(4, 3),
            format!("{home} is 2 hexes away. Cities must be at least four hexes apart."),
        ),
        (
            hex(13, 3),
            format!("The land belongs to {rival}, so a city of theirs is too close."),
        ),
    ] {
        assert_eq!(says(&mut table, at), [""; 0], "{at}");
        point(&mut table, Hands::Keyboard, at);
        assert!(
            table.reads("No city here") && table.reads(&why),
            "{at}: {why}"
        );
        assert!(!table.reads("A city here"));
    }
}

fn road(at: Hex, terrain: &str) -> Value {
    json!({"at": at, "terrain": terrain, "road": "complete"})
}

fn road_from_home(length: u16) -> Vec<Value> {
    (3..3 + length)
        .map(|column| road(hex(column, 3), "plain"))
        .collect()
}

fn connects_as_foretold(game: &Game) -> bool {
    let after = game.found().unwrap().seen();
    let city = nameless(after.cities.last().unwrap());
    let book = game.session.world().rulebook();
    let forecast = game.seen().preview_founding(book, settler_of(game).at, &[]);
    assert_eq!(forecast.unwrap(), city);
    city.connection.pays()
}

#[test]
fn the_road_a_site_needs_is_the_road_that_joins_it() {
    let site = hex(8, 3);
    let scouts = json!([scout(2, hex(6, 3))]);
    let with = |length| country(json!(road_from_home(length)), json!({"units": scouts}));
    let game = with(2);
    let home = own_city(&game);
    let seen = game.seen();
    let ways = seen.road_ways(game.session.world().rulebook(), &seen.effects);
    let way = ways.unwrap().from_new_city(site).unwrap();
    assert_eq!(way.unpaved.len(), 3);
    let mut table = with_the_settler("road", &game, LAPTOP);
    let needed = format!("− To join {home}: 3 more hexes of road, about 9 turns for one worker");
    assert!(says(&mut table, site).contains(&needed));

    for missing in 0..=way.unpaved.len() {
        let laid = way.unpaved.iter().enumerate();
        let laid = laid.filter(|&(index, _)| index != missing);
        let laid = laid.map(|(_, &at)| road(at, "plain"));
        let tiles: Vec<_> = road_from_home(2).into_iter().chain(laid).collect();
        let game = country(json!(tiles), json!({"units": scouts}));
        let joins = missing == way.unpaved.len();
        assert_eq!(connects_as_foretold(&game), joins, "{missing}");
        let mut table = with_the_settler(&format!("road-{missing}"), &game, LAPTOP);
        let at_once = format!("+ Road joins it to {home} at once");
        assert_eq!(says(&mut table, site).contains(&at_once), joins);
        point(&mut table, Hands::Keyboard, site);
        let gold = if joins { "+3 gold" } else { "+1 gold" };
        assert!(figures(&table, "At first").contains(&gold.to_owned()));
    }

    let game = country(json!([]), json!({"units": scouts, "sources": []}));
    let mut table = with_the_settler("road-locked", &game, LAPTOP);
    let locked = format!("− A road to {home} needs Stone cutting first");
    assert!(says(&mut table, site).contains(&locked));
}

fn behind_the_pass(is_open: bool, bypass: bool) -> Game {
    let scenario: Value = serde_json::from_str(PASS).unwrap();
    let mut world = scenario["world"].clone();
    let cities = world["cities"].as_array_mut().unwrap();
    cities.remove(1);
    world["settler"]["at"] = json!(hex(8, 2));
    let units = world["units"].as_array_mut().unwrap();
    units.push(scout(10, hex(7, 3)));
    if !is_open {
        world["passage_rights"] = json!([]);
    }
    if !bypass {
        let block = json!({"at": hex(5, 4), "terrain": "mountain"});
        world["map"]["tiles"].as_array_mut().unwrap().push(block);
        world["units"][0]["at"] = json!(hex(4, 4));
    }
    let world = serde_json::from_value(world).unwrap();
    Game {
        name: "pass".into(),
        rules: RULES,
        session: Session::new(world, RULES).unwrap(),
    }
}

#[test]
fn a_site_behind_a_pass_names_whose_passage_it_needs() {
    let site = hex(8, 2);
    let game = behind_the_pass(true, true);
    let home = own_city(&game);
    let mut table = with_the_settler("pass-open", &game, LAPTOP);
    let rival = table.app().view().name_of(ActorId(2)).to_owned();
    let through = format!("− Its road needs passage through {rival}");
    let at_once = format!("+ Road joins it to {home} at once");
    let said = says(&mut table, site);
    assert!(
        said.contains(&through) && said.contains(&at_once),
        "{said:?}"
    );
    assert!(connects_as_foretold(&game));

    let game = behind_the_pass(false, true);
    let mut table = with_the_settler("pass-closed", &game, LAPTOP);
    let said = says(&mut table, site);
    let round = format!("− To join {home}: 1 more hex of road, column 5, row 4, about 3 turns");
    assert!(said.iter().any(|line| line.starts_with(&round)), "{said:?}");
    assert!(!said.contains(&through));
    assert!(!connects_as_foretold(&game));

    let game = behind_the_pass(false, false);
    let mut table = with_the_settler("pass-only", &game, LAPTOP);
    let none = format!("− No way for a road to {home} is known");
    assert!(says(&mut table, site).contains(&none));
}

fn signed(hundredths: i128) -> String {
    let sign = if hundredths < 0 { '−' } else { '+' };
    let (whole, part) = (hundredths.abs() / 100, hundredths.abs() % 100);
    match part {
        0 => format!("{sign}{whole}"),
        _ => format!("{sign}{whole}.{part:02}"),
    }
}

fn left_over(city: &CityView) -> Vec<String> {
    let total = &city.output;
    let food = total.food.hundredths() - 200 * i128::from(city.population);
    let others = [
        ("production", total.production),
        ("gold", total.gold),
        ("science", total.science),
        ("culture", total.culture),
    ];
    let others = others.map(|(name, amount)| (name, amount.hundredths()));
    let others = others.into_iter().filter(|&(_, amount)| amount != 0);
    let all = [("food", food)].into_iter().chain(others);
    all.map(|(name, amount)| format!("{} {name}", signed(amount)))
        .collect()
}

fn compare_the_panel(game: &Game, most: usize) -> usize {
    let far = game.seen();
    let Some(game) = game.with_settler_at(settler_or_home(&far)) else {
        return 0;
    };
    let far = game.seen();
    let mut table = with_the_settler(&format!("panel-{}", game.name), &game, LAPTOP);
    let mut compared = 0;
    for at in sample(&game, 150) {
        let Some(standing) = game.with_settler_at(at) else {
            continue;
        };
        let Ok(founded) = standing.found() else {
            continue;
        };
        let after = founded.seen();
        if !knew_it_all(&far, &after, at) || at == settler_of(&game).at {
            continue;
        }
        let context = format!("{} at {at}", game.name);
        let city = after.cities.last().unwrap();
        let grown = founded.grown().seen();
        point(&mut table, Hands::Keyboard, at);
        assert_eq!(figures(&table, "At first"), left_over(city), "{context}");
        let grown = left_over(grown.cities.last().unwrap());
        assert_eq!(figures(&table, "With 5 citizens"), grown, "{context}");

        stay_inside_the_panel(&table);
        let said = reasons(&table);
        let line = |part: &str| said.iter().find(|line| line.contains(part));
        let around: Vec<_> = within_reach(&far, at).filter(|&tile| tile != at).collect();
        let is_taken = |tile: &Hex| owned_by_others(&after, Some(city.city), *tile);
        let taken = around.iter().filter(|tile| is_taken(tile)).count();
        let others: Vec<_> = far.known_centers().collect();
        let is_shared = |tile: &Hex| others.iter().any(|other| other.distance(*tile) <= 3);
        let shared = around
            .iter()
            .filter(|tile| !is_taken(tile) && is_shared(tile));
        let unseen = around.iter().filter(|tile| !far.map.visible.contains(tile));
        for (count, what) in [
            (taken, "taken"),
            (shared.count(), "shared with other cities"),
            (unseen.count(), "out of sight"),
            (0, "unexplored"),
        ] {
            match count {
                0 => assert_eq!(line(&format!(" {what}")), None, "{context}"),
                _ => assert!(
                    line(&format!(" {count} {what}")).is_some(),
                    "{context}: {said:?}"
                ),
            }
        }
        let nearest = others.iter().map(|other| other.distance(at)).min().unwrap();
        assert!(
            line(&format!(" is {nearest} hexes away")).is_some(),
            "{context}: {said:?}"
        );
        let joins = line("at once").is_some();
        assert_eq!(joins, city.connection.pays(), "{context}");

        let land = land_it_could_claim(&after, city);
        let found = land
            .iter()
            .filter_map(|tile| after.map.tiles[tile].tile.resource);
        let found: Vec<_> = found.collect();
        let owned = after.cities.iter().filter(|other| other.city != city.city);
        let owned = owned.flat_map(|other| &other.territory);
        let owned: BTreeSet<_> = owned
            .filter_map(|tile| after.map.tiles[tile].tile.resource)
            .collect();
        let listed = line("In reach: ").map_or("", |line| line);
        for &resource in &found {
            let count = found.iter().filter(|&&other| other == resource).count();
            let count = if count > 1 {
                format!("{count} ")
            } else {
                String::new()
            };
            let book = game.session.world().rulebook();
            let is_new = book.resource_kind(resource) == Some(ResourceKind::Luxury)
                && !owned.contains(&resource);
            let new = if is_new { "new " } else { "" };
            let name = format!("{count}{new}{}", resource.id().replace('_', " "));
            let mut listed = listed.split(": ").last().unwrap().split(", ");
            assert!(
                listed.any(|item| item == name),
                "{context}: {name} in {said:?}"
            );
        }
        compared += 1;
        if compared == most {
            break;
        }
    }
    compared
}

fn settler_or_home(seen: &Observation) -> Hex {
    let units = seen.map.units.iter();
    let mut settlers = units.filter(|unit| unit.kind == UnitKind::Settler);
    settlers
        .next()
        .map_or_else(|| seen.cities[0].at, |unit| unit.at)
}

#[test]
fn every_line_of_the_panel_agrees_with_the_city_founded_there() {
    let games = [
        || opening_at(12),
        || opening_at(30),
        || campaign_at(4, 30),
        || campaign_at(5, 45),
    ];
    let compared = thread::scope(|scope| {
        let workers = games.map(|game| scope.spawn(move || compare_the_panel(&game(), 12)));
        workers.map(|worker| worker.join().unwrap())
    });
    println!("sites whose panel was compared: {compared:?}");
    assert!(compared.iter().sum::<usize>() >= 24, "{compared:?}");
}

fn near_a_hidden_city(is_there: bool) -> Game {
    let hidden = if is_there { hex(11, 3) } else { hex(16, 3) };
    let cities = json!([city(1, hex(2, 3)), city(2, hidden)]);
    country(
        rich_land(),
        json!({"cities": cities, "units": [scout(2, hex(6, 3))]}),
    )
}

fn said_beyond_the_button(table: &Table) -> Vec<String> {
    let texts = table.texts().into_iter().map(|(text, _)| text);
    let button = ["Found a city", "Cities must be at least four hexes apart."];
    texts
        .filter(|text| !button.contains(&text.as_str()))
        .collect()
}

#[test]
fn a_city_out_of_sight_changes_no_mark_and_no_reason() {
    let games = [false, true].map(near_a_hidden_city);
    let [open, barred] = &games;
    let home = settler_of(open).at;
    assert!(barred.seen().map.blocked_sites.contains(&home));
    assert_eq!(open.seen().map.tiles, barred.seen().map.tiles);
    let mut tables = [("open", open), ("barred", barred)]
        .map(|(name, game)| with_the_settler(&format!("hidden-{name}"), game, LAPTOP));
    let known: Vec<_> = open.seen().map.tiles.keys().copied().collect();
    for step in [hex(8, 3), hex(7, 3), hex(7, 4)] {
        let [one, other] = &mut tables;
        for table in [&mut *one, &mut *other] {
            let settler = settler_of(open);
            if table.app().view().unit(settler.id).unwrap().at != step {
                table.point(Hands::Keyboard, step);
                table.key(Key::M);
                table.select(Hands::Keyboard, step, Selection::Unit(settler.id));
            }
        }
        assert!(!marked(one).is_empty());
        assert_eq!(marked(one), marked(other), "settler at {step}");
        for &at in &known {
            for table in [&mut *one, &mut *other] {
                point(table, Hands::Keyboard, at);
            }
            if at != step {
                assert_eq!(said_beyond_the_button(one), said_beyond_the_button(other));
            }
        }
        for table in [&mut *one, &mut *other] {
            point(table, Hands::Keyboard, step);
        }
        let is_barred = barred_at(other, step);
        assert_eq!(is_barred, step.distance(hex(11, 3)) < 4);
        assert!(one.reads("A city here") && one.has_button("Found a city"));
        assert_eq!(other.reads("A city here"), !is_barred, "{step}");
        let refusal = "Cities must be at least four hexes apart.";
        assert_eq!(other.reads(refusal), is_barred, "{step}");
    }
}

fn barred_at(table: &Table, at: Hex) -> bool {
    table
        .app()
        .view()
        .observation
        .map
        .blocked_sites
        .contains(&at)
}

#[test]
fn marks_are_open_sites_apart_from_each_other_and_only_for_a_settler() {
    for game in [
        opening_at(1),
        opening_at(12),
        campaign_at(1, 1),
        campaign_at(4, 30),
    ] {
        let seen = game.seen();
        let Some(game) = game.with_settler_at(settler_or_home(&seen)) else {
            panic!("{} has no unit to settle with", game.name);
        };
        let seen = game.seen();
        let name = format!("marks-{}", game.name);
        let mut table = with_the_settler(&name, &game, MONITOR);
        let sites = marked(&table);
        println!("{name}: {} marks in view", sites.len());
        assert!(!sites.is_empty(), "{name}");
        for (index, &at) in sites.iter().enumerate() {
            assert_eq!(seen.bars_founding(at), None, "{name}: {at}");
            let mut others = sites[index + 1..].iter();
            assert!(
                others.all(|other| other.distance(at) >= CITY_SPACING),
                "{name}"
            );
            point(&mut table, Hands::Keyboard, at);
            assert!(table.reads("Among the best sites you know"), "{name}: {at}");
        }
        table.key(Key::Escape);
        assert_eq!(marked(&table), []);
        assert!(!table.reads("A city here"));
        let mut others = seen.map.units.iter();
        let other = others.find(|unit| unit.kind != UnitKind::Settler);
        if let Some(other) = other {
            table.select(Hands::Keyboard, other.at, Selection::Unit(other.id));
            assert_eq!(marked(&table), []);
            assert!(!table.reads("A city here"));
        }
    }
}

fn with_stale_land_beside_a_seen_city() -> Game {
    let rich = |at| json!({"at": at, "yields": {"food": 3, "production": 3}});
    let tiles = json!([
        rich(hex(12, 2)),
        rich(hex(12, 3)),
        rich(hex(11, 2)),
        rich(hex(11, 3))
    ]);
    let cities = json!([city(1, hex(2, 3)), city(2, hex(14, 3))]);
    let units = json!([scout(2, hex(12, 3))]);
    let game = country(tiles, json!({"cities": cities, "units": units}));
    let mut session = edited(&game.session, RULES, &copy_name(), |_| {}).unwrap();
    let path = vec![hex(11, 3), hex(10, 3)];
    let unit = UnitId(2);
    session.play(HUMAN, &Order::Move { unit, path }).unwrap();
    let seen = session.world().observe();
    let beside = hex(13, 3);
    assert!(!seen.map.visible.contains(&beside));
    assert!(seen.map.tiles[&hex(14, 3)].foreign_city.is_some());
    let known = &seen.map.tiles[&beside];
    assert_eq!(known.foreign_owner, Some(ActorId(2)));
    let mut before_the_city = known.clone();
    before_the_city.foreign_owner = None;
    let [known, before_the_city] =
        [known, &before_the_city].map(|tile| serde_json::to_string(tile).unwrap());
    let session = edited(&session, RULES, &copy_name(), |payload| {
        assert!(payload.contains(&known), "{known}");
        *payload = payload.replacen(&known, &before_the_city, 1);
    });
    Game {
        name: "stale".into(),
        rules: RULES,
        session: session.unwrap(),
    }
}

#[test]
fn no_mark_is_too_close_to_a_city_already_seen() {
    let game = with_stale_land_beside_a_seen_city();
    let seen = game.seen();
    let table = with_the_settler("stale-land", &game, MONITOR);
    let sites = marked(&table);
    assert!(!sites.is_empty());
    for at in sites {
        assert_eq!(seen.bars_founding(at), None, "{at}");
    }
}

#[test]
fn a_site_under_two_units_is_told_by_the_panel_alone() {
    let marked_with = |more: Value| {
        let game = country(rich_land(), json!({"units": more}));
        let table = with_the_settler("two-units", &game, LAPTOP);
        marked(&table)
    };
    let watch = scout(2, hex(11, 3));
    let mut sites = marked_with(json!([watch])).into_iter();
    let site = sites.find(|&at| at != hex(8, 3)).unwrap();
    let worker = json!({"owner": 1, "id": 3, "kind": "worker", "at": site});
    assert!(marked_with(json!([watch, worker])).contains(&site));
    let units = json!([watch, worker, scout(4, site)]);
    let game = country(rich_land(), json!({"units": units}));
    let mut table = with_the_settler("two-units", &game, LAPTOP);
    assert!(!marked(&table).contains(&site));
    point(&mut table, Hands::Keyboard, site);
    assert!(table.reads("+ Among the best sites you know"));
}

#[test]
fn a_first_settler_is_told_about_foreign_land_without_a_known_city() {
    let units = json!([scout(2, hex(11, 3))]);
    let cities = json!([city(2, hex(14, 3))]);
    let game = country(rich_land(), json!({"cities": cities, "units": units}));
    let seen = game.seen();
    assert_eq!(seen.known_centers().count(), 0);
    let site = hex(10, 3);
    let foreign = within_reach(&seen, site).filter(|&at| owned_by_others(&seen, None, at));
    let foreign = foreign.count();
    assert!(foreign > 0);
    let mut table = with_the_settler("first-beside-foreign", &game, LAPTOP);
    let taken = format!("− Of 36 hexes in reach, {foreign} taken");
    assert!(says(&mut table, site).contains(&taken));
}

#[test]
fn land_another_settler_is_sent_to_is_left_to_it() {
    let units = json!([
        scout(2, hex(11, 3)),
        {"owner": 1, "id": 3, "kind": "settler", "at": hex(9, 2)}
    ]);
    let game = country(rich_land(), json!({"units": units}));
    let mut table = seated("two-settlers", &game, LAPTOP);
    let (first, second) = (UnitId(1), UnitId(3));
    table.select(Hands::Keyboard, hex(8, 3), Selection::Unit(first));
    let before = marked(&table);
    let taken = *before.iter().max_by_key(|at| at.column).unwrap();
    table.select(Hands::Keyboard, hex(9, 2), Selection::Unit(second));
    assert!(marked(&table).contains(&taken));
    let far = hex(16, 3);
    table.point(Hands::Keyboard, far);
    table.key(Key::M);
    assert!(table.app().view().standing.contains_key(&second));
    table.select(Hands::Keyboard, hex(8, 3), Selection::Unit(first));
    assert!(
        marked(&table)
            .iter()
            .all(|at| at.distance(far) >= CITY_SPACING)
    );
    let warning = format!("− Another settler is on its way to {far}");
    assert!(says(&mut table, hex(13, 3)).contains(&warning));
    assert!(!says(&mut table, hex(8, 3)).contains(&warning));
}

#[test]
fn a_first_city_is_weighed_without_a_capital() {
    let game = opening_at(1);
    let mut table = with_the_settler("first-site", &game, LAPTOP);
    let at = settler_of(&game).at;
    let said = says(&mut table, at);
    println!("{:?} {said:?}", marked(&table));
    for absent in ["road", "Road", "hexes away"] {
        assert!(!said.iter().any(|line| line.contains(absent)), "{said:?}");
    }
    point(&mut table, Hands::Keyboard, at);
    let after = game.found().unwrap().seen();
    assert_eq!(figures(&table, "At first"), left_over(&after.cities[0]));
}

fn tokens(table: &Table) -> Vec<Rect> {
    let reach = (table.app().projection().radius * 0.3).max(6.5);
    let shapes = table.shapes().into_iter();
    let circles = shapes.filter_map(|(shape, _)| match shape {
        Shape::Circle(circle) if circle.fill == OWN => Some(circle),
        _ => None,
    });
    let tokens = circles.filter(|circle| (circle.radius - reach).abs() < 0.01);
    tokens
        .map(|circle| Rect::from_center_size(circle.center, Vec2::splat(2.0 * reach)))
        .collect()
}

fn marks_stay_clear(game: &Game) {
    let mut table = with_the_settler(&format!("clear-{}", game.name), game, LAPTOP);
    let settler = settler_of(game).at;
    table.key(Key::Y);
    table.key(Key::V);
    for _ in 0..KEYS_FROM_LARGEST_TO_SMALLEST {
        table.key(Key::Equals);
    }
    let mut own_hex_marked = 0;
    for level in 0..KEYS_FROM_LARGEST_TO_SMALLEST {
        table.key(Key::C);
        let marks = marks(&table);
        let context = format!("{} at zoom {level}", game.name);
        let place = table.app().projection();
        for (at, mark) in &marks {
            let bounds = Rect::from_points(&place.corners(*at));
            assert!(bounds.contains_rect(*mark), "{context}: {at}");
            for (text, rect) in table.map_texts() {
                assert!(!rect.intersects(*mark), "{context}: {text:?} on {at}");
            }
        }
        let own = marks.iter().find(|(at, _)| *at == settler);
        if let Some((_, mark)) = own {
            let token = tokens(&table)
                .into_iter()
                .find(|token| place.hex_at(token.center(), game.seen().map.size) == Some(settler));
            let apart = token.unwrap().center().distance(mark.center());
            let reach = (token.unwrap().width() + mark.width()) / 2.0;
            assert!(apart >= reach, "{context}: {apart} of {reach}");
            own_hex_marked += 1;
        }
        table.key(Key::Minus);
    }
    println!("{}: own hex marked at {own_hex_marked} zooms", game.name);
}

#[test]
fn marks_cover_no_text_and_no_settler_at_any_zoom() {
    let games = [|| opening_at(30), || campaign_at(4, 30)];
    thread::scope(|scope| {
        for game in games {
            scope.spawn(move || {
                let game = game();
                let game = game.with_settler_at(settler_or_home(&game.seen())).unwrap();
                marks_stay_clear(&game);
                let table = with_the_settler(&format!("own-{}", game.name), &game, LAPTOP);
                let stays_marked = |at: &Hex| {
                    let game = game.with_settler_at(*at)?;
                    let name = format!("on-{}", game.name);
                    let table = with_the_settler(&name, &game, LAPTOP);
                    marked(&table).contains(at).then_some(game)
                };
                let game = marked(&table).iter().find_map(stays_marked).unwrap();
                marks_stay_clear(&game);
            });
        }
    });
}
