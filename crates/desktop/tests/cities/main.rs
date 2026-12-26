#[allow(dead_code)]
#[path = "../first_cities/measure.rs"]
mod measure;
mod real_window;
#[allow(dead_code)]
#[path = "../first_cities/table.rs"]
mod table;
#[allow(dead_code)]
#[path = "../first_cities/window.rs"]
mod window;

use std::collections::BTreeSet;
use std::fs;

use desktop::Selection;
use eframe::egui::{Key, Rect, Vec2, vec2};
use rivals::{Memory, Turn};
use serde_json::value::RawValue;
use serde_json::{Value, json};
use session::Session;
use sim::{
    ActorId, CityId, CityView, Content, Hex, Order, Output, Position, Product, ProductKind,
    Quantity, UnitDefinition, UnitId, UnitKind, World, WorldDefinition,
};
use table::{Hands, Table, fresh_folder, title};

const RULES: &str = include_str!("../../../../content/rules.json");
const OPENING: &str = include_str!("../../../../scenarios/rival.json");
const HUMAN: ActorId = ActorId(1);
const RIVAL: ActorId = ActorId(2);
const LAPTOP: Vec2 = vec2(1128.0, 752.0);
const LAST_ROUND: u32 = 60;
const PANEL_MARGIN: f32 = 12.0;
const FARTHEST: usize = 4;
const ZOOM_LEVELS: usize = 10;

fn opening() -> WorldDefinition {
    let scenario: Value = serde_json::from_str(OPENING).unwrap();
    serde_json::from_value(scenario["world"].clone()).unwrap()
}

fn games_every(rounds: u32, copies: &str) -> Vec<Session> {
    let folder = fresh_folder(copies);
    fs::create_dir_all(&folder).unwrap();
    let path = folder.join("copy.json");
    let mut game = Session::new(opening(), RULES).unwrap();
    let book = game.world().rulebook().clone();
    let mut memory = Memory::default();
    let mut games = Vec::new();
    while game.world().round() <= LAST_ROUND {
        let round = game.world().round();
        let mut turn = Turn::new(&mut memory);
        loop {
            let decision = turn.next(&game.world().observe(), &book);
            game.play(HUMAN, &decision.order).unwrap();
            if decision.order == Order::EndTurn {
                break;
            }
        }
        if round.is_multiple_of(rounds) {
            game.save(&path).unwrap();
            games.push(Session::load(&path, RULES).unwrap());
        }
    }
    games
}

fn reopen(table: &mut Table, game: &Session) {
    fs::create_dir_all(&table.folder).unwrap();
    game.save(&table.folder.join("quicksave.json")).unwrap();
    table.key(Key::F9);
    assert_eq!(table.app().view().observation, game.world().observe());
}

struct Ledger {
    hundredths: [i128; 5],
    citizens: u32,
}

fn ledger(world: &World, id: CityId) -> Ledger {
    let Output {
        food,
        production,
        gold,
        science,
        culture,
    } = world.explain_city(id).unwrap().total;
    let citizens = world.inspect_city(id).unwrap().population;
    let eaten = 200 * i128::from(citizens);
    let mut hundredths = [food, production, gold, science, culture].map(Quantity::hundredths);
    hundredths[0] -= eaten;
    Ledger {
        hundredths,
        citizens,
    }
}

fn edited(world: &World, edit: impl FnOnce(&mut String)) -> World {
    let mut text = serde_json::to_string(&world.position()).unwrap();
    edit(&mut text);
    let position: Position = serde_json::from_str(&text).unwrap();
    World::restore(&opening(), Content::load(RULES).unwrap(), position).unwrap()
}

fn owning(world: &World, id: CityId, building: &str) -> (World, u32) {
    let before = serde_json::to_string(world.effects()).unwrap();
    let mut effects: Value = serde_json::from_str(&before).unwrap();
    let owned = &mut effects["buildings"][id.0.to_string()];
    match owned.as_array_mut() {
        Some(owned) => owned.push(json!(building)),
        None => *owned = json!([building]),
    }
    let paid = effects["grants_paid"].as_array_mut().unwrap();
    let grants = building == "workshop" && !paid.contains(&json!(building));
    if grants {
        paid.push(json!(building));
        effects["workers"] = json!(effects["workers"].as_u64().unwrap() + 1);
    }
    let with = edited(world, |text| {
        *text = text.replacen(&before, &effects.to_string(), 1);
    });
    (with, u32::from(grants))
}

fn without_a_citizen(world: &World, city: &CityView) -> World {
    edited(world, |text| {
        let start = text.find(&format!("{{\"id\":{},\"at\"", city.city.0));
        let (before, after) = text.split_at(start.unwrap());
        let size = |citizens: u32| format!("\"population\":{citizens},");
        let smaller = size(city.population - 1);
        *text = before.to_owned() + &after.replacen(&size(city.population), &smaller, 1);
    })
}

fn making(world: &World, city: CityId, queue: &[&str]) -> World {
    let mut world = world.clone();
    let queue = queue.iter().map(|&id| id.to_owned()).collect();
    world.apply(&Order::SetProduction { city, queue }).unwrap();
    world
}

fn signed(hundredths: i128) -> String {
    let sign = if hundredths < 0 { '−' } else { '+' };
    let (whole, part) = (hundredths.abs() / 100, hundredths.abs() % 100);
    match part {
        0 => format!("{sign}{whole}"),
        _ => format!("{sign}{whole}.{part:02}"),
    }
}

fn expected_changes(world: &World, city: &CityView, product: Product) -> Vec<(String, String)> {
    let id = city.city;
    let (without, with, free_workers) = match product.kind {
        ProductKind::Building => {
            let (with, free_workers) = owning(world, id, product.id);
            (world.clone(), with, free_workers)
        }
        ProductKind::Unit(UnitKind::Settler) => (world.clone(), without_a_citizen(world, city), 0),
        ProductKind::Unit(_) => (world.clone(), world.clone(), 0),
        ProductKind::Process => (making(world, id, &[]), making(world, id, &[product.id]), 0),
    };
    let (without, with) = (ledger(&without, id), ledger(&with, id));
    let mut changes = Vec::new();
    if with.citizens < without.citizens {
        changes.push(("−1".to_owned(), "citizen".to_owned()));
    }
    let names = ["food", "production", "gold", "science", "culture"];
    for (index, name) in names.into_iter().enumerate() {
        let change = with.hundredths[index] - without.hundredths[index];
        if change != 0 {
            changes.push((signed(change), name.to_owned()));
        }
    }
    if free_workers > 0 {
        changes.push((format!("+{free_workers}"), "free worker".to_owned()));
    }
    changes
}

#[test]
fn every_choice_shows_its_time_and_what_the_ledger_would_gain() {
    let mut table = Table::open(fresh_folder("choices"), LAPTOP);
    let mut kinds = BTreeSet::new();
    let (mut free, mut paid) = (0, 0);
    for game in games_every(1, "choices-copy") {
        reopen(&mut table, &game);
        let world = game.world();
        let seen = world.observe();
        let book = world.rulebook();
        for city in &seen.cities {
            table.select(Hands::Keyboard, city.at, Selection::City(city.city));
            let offers = book.products(city, &seen.effects);
            let shown = offers.filter(|product| {
                product.kind != ProductKind::Building
                    || !city.queue.iter().any(|id| id == product.id)
            });
            let mut count = 0;
            for product in shown {
                let context = format!("round {} {:?} {}", world.round(), city.city, product.id);
                let time = match book.turns_to_finish(city, product.id) {
                    _ if product.cost.is_none() => "ongoing".to_owned(),
                    Some(1) => "1 turn".to_owned(),
                    Some(turns) => format!("{turns} turns"),
                    None => "stalled".to_owned(),
                };
                let changes = expected_changes(world, city, product);
                let name = format!("Add {}", title(product.id));
                let words = changes.iter().map(|(n, what)| format!("{n} {what}"));
                let words: Vec<_> = [time.clone()].into_iter().chain(words).collect();
                assert_eq!(table.described(&name), words.join(", "), "{context}");
                let button = table.button(&name);
                let panel = table.app().projection().area.right();
                assert!(button.left() > panel, "{context}: {button}");
                assert_eq!(button.right(), LAPTOP.x - PANEL_MARGIN, "{context}");
                let mut drawn = table.painted_in(button);
                drawn.retain(|text| text.parse::<u8>().is_err() || text.starts_with('+'));
                drawn.sort();
                let figures = changes.iter().map(|(n, _)| n.clone());
                let mut expected: Vec<_> = figures.chain([title(product.id), time]).collect();
                expected.sort();
                assert_eq!(drawn, expected, "{context}");
                assert_eq!(overlapping(&table.painted()), None, "{context}");
                if product.id == "workshop" {
                    let promised = changes.iter().any(|(_, what)| what == "free worker");
                    free += usize::from(promised);
                    paid += usize::from(!promised);
                }
                kinds.insert(product.id.to_owned());
                count += 1;
            }
            assert_eq!(table.options().len(), count);
        }
    }
    assert!(kinds.len() >= 10, "{kinds:?}");
    assert!(free > 0 && paid > 0, "{free} workers promised, {paid} not");
}

#[test]
fn the_first_choices_of_the_opening_read_as_in_the_worked_example() {
    let mut table = Table::open(fresh_folder("first-choices"), LAPTOP);
    let settler = UnitId(1);
    table.give(Hands::Pointer, &Order::FoundCity { settler });
    let rows: [&[&str]; 4] = [
        &["1", "Worker", "9 turns"],
        &["2", "Storehouse", "+2", "8 turns"],
        &["3", "Workshop", "+3", "+1", "15 turns"],
        &["4", "Day labor", "+0.50", "ongoing"],
    ];
    let options = table.options();
    assert_eq!(options.len(), rows.len());
    for (option, row) in options.iter().zip(rows) {
        assert_eq!(table.painted_in(table.button(option)), row);
    }
    let workshop = "15 turns, +3 production, +1 free worker";
    assert_eq!(table.described("Add Workshop"), workshop);
    assert_eq!(table.described("Add Day labor"), "ongoing, +0.50 gold");
    assert!(table.reads("Settler: Needs four citizens."));
}

fn map_texts(table: &Table) -> Vec<(String, Rect)> {
    let buttons = table.buttons();
    let mut texts = table.painted();
    texts.retain(|(_, rect)| {
        let covered = buttons.iter().any(|(_, over)| over.contains_rect(*rect));
        table.app().projection().area.contains_rect(*rect) && !covered
    });
    texts
}

fn banner(table: &Table, at: Hex) -> Vec<String> {
    let place = table.app().projection();
    let middle = place.center_of(at);
    let below = Rect::from_min_max(
        middle - vec2(place.radius * 2.0, 0.0),
        middle + vec2(place.radius * 2.0, place.radius * 1.5),
    );
    let mut texts = map_texts(table);
    texts.retain(|(_, rect)| below.contains(rect.center()));
    texts.into_iter().map(|(text, _)| text).collect()
}

fn expected_banner(table: &Table, city: &CityView) -> Vec<String> {
    let mut banner = vec![city.population.to_string(), city.name.clone()];
    banner.push(match city.turns_to_grow() {
        Some(turns) => turns.to_string(),
        None if city.food_surplus < Quantity::default() => "!".to_owned(),
        None => "–".to_owned(),
    });
    let book = &table.app().view().book;
    match city.queue.first() {
        None => banner.push("Nothing queued".to_owned()),
        Some(id) => {
            banner.push(title(id));
            let turns = book.turns_to_finish(city, id);
            banner.extend(turns.map(|turns| turns.to_string()));
        }
    }
    banner
}

fn center_on(table: &mut Table, at: Hex) {
    table.point(Hands::Keyboard, at);
    table.key(Key::C);
}

#[test]
fn banners_show_growth_and_the_work_in_hand() {
    let mut table = Table::open(fresh_folder("banners"), LAPTOP);
    let mut idle = 0;
    for game in games_every(4, "banners-copy") {
        reopen(&mut table, &game);
        for city in game.world().observe().cities {
            center_on(&mut table, city.at);
            let expected = expected_banner(&table, &city);
            assert_eq!(banner(&table, city.at), expected, "{:?}", city.city);
            idle += usize::from(city.queue.is_empty());
        }
    }
    assert!(idle > 0, "no city was without work");
}

fn overlapping(texts: &[(String, Rect)]) -> Option<(&str, &str)> {
    texts.iter().enumerate().find_map(|(index, (text, rect))| {
        let mut others = texts[index + 1..].iter();
        let touched = others.find(|(_, other)| rect.shrink(0.5).intersects(other.shrink(0.5)));
        touched.map(|(other, _)| (text.as_str(), other.as_str()))
    })
}

#[test]
fn a_banner_says_less_from_far_away_and_never_runs_into_the_yields() {
    let mut table = Table::open(fresh_folder("zooms"), LAPTOP);
    let games = games_every(40, "zooms-copy");
    reopen(&mut table, &games[0]);
    let seen = games[0].world().observe();
    let capital = &seen.cities[0];
    let full = expected_banner(&table, capital);
    let short = &full[..2];
    for with_yields in [false, true] {
        center_on(&mut table, capital.at);
        table.key(Key::Escape);
        for _ in 0..FARTHEST {
            table.key(Key::Minus);
        }
        let mut amounts = Vec::new();
        for level in 0..ZOOM_LEVELS {
            let texts = map_texts(&table);
            let shown = banner(&table, capital.at);
            let shown = shown.iter().filter(|text| full.contains(text)).count();
            amounts.push(shown);
            if level >= FARTHEST {
                assert_eq!(
                    overlapping(&texts),
                    None,
                    "zoom {level}, yields {with_yields}"
                );
            }
            for (text, rect) in texts.iter().filter(|(text, _)| short.contains(text)) {
                assert!(rect.height() >= 14.0, "{text} is {} high", rect.height());
            }
            table.key(Key::Plus);
        }
        println!("yields {with_yields}: {amounts:?} of {}", full.len());
        assert!(amounts.is_sorted(), "{amounts:?}");
        assert_eq!(amounts[0], short.len());
        assert_eq!(amounts.last(), Some(&full.len()));
        if !with_yields {
            assert_eq!(amounts[FARTHEST], full.len(), "the usual zoom shows it all");
        }
        for _ in FARTHEST..ZOOM_LEVELS {
            table.key(Key::Minus);
        }
        table.key(Key::Y);
    }
}

fn watched_rival(work: &str, idle_rounds: usize) -> (Session, CityView) {
    let at = |column: u16| Hex { column, row: 1 };
    let unit = |owner, id, kind, at| UnitDefinition {
        id: UnitId(id),
        owner,
        kind,
        at,
    };
    let mut world: WorldDefinition = serde_json::from_value(json!({
        "map": {"columns": 14, "rows": 3, "tiles": []},
        "city_center": {"food": 3, "production": 2}, "buildings": [],
        "rivals": [{"actor": RIVAL}],
        "settler": {"id": 1, "at": at(0)}
    }))
    .unwrap();
    world.units = vec![
        unit(HUMAN, 2, UnitKind::Warrior, at(7)),
        unit(RIVAL, 1, UnitKind::Settler, at(8)),
    ];
    let mut game = Session::new(world, RULES).unwrap();
    game.play(HUMAN, &Order::EndTurn).unwrap();
    let settler = UnitId(1);
    game.play(RIVAL, &Order::FoundCity { settler }).unwrap();
    let order = Order::SetProduction {
        city: CityId(1),
        queue: vec![work.to_owned()],
    };
    game.play(RIVAL, &order).unwrap();
    for _ in 0..idle_rounds {
        game.play(RIVAL, &Order::EndTurn).unwrap();
        game.play(HUMAN, &Order::EndTurn).unwrap();
    }
    let hidden = game.world().observe().cities[0].clone();
    game.play(RIVAL, &Order::EndTurn).unwrap();
    (game, hidden)
}

#[test]
fn a_foreign_banner_shows_only_the_city_and_whose_it_is() {
    let city = Hex { column: 8, row: 1 };
    let mut pictures = Vec::new();
    let mut secrets = Vec::new();
    for work in ["storehouse", "day_labor"] {
        let (game, hidden) = watched_rival(work, 10);
        let mut table = Table::open(fresh_folder(&format!("watched-{work}")), LAPTOP);
        reopen(&mut table, &game);
        center_on(&mut table, city);
        table.key(Key::Escape);
        assert_eq!(banner(&table, city), ["Tyre", "Phoenicia"]);
        assert!(table.reads("Tyre, a city of Phoenicia"));
        for _ in 0..FARTHEST {
            table.key(Key::Plus);
        }
        assert_eq!(banner(&table, city), ["Tyre", "Phoenicia"], "close up");
        pictures.push(table.painted());
        secrets.push(hidden);
    }
    let [with, without] = &secrets[..] else {
        unreachable!()
    };
    assert_ne!(with.population, without.population);
    assert_ne!(with.queue, without.queue);
    assert_eq!(pictures[0], pictures[1]);
}

fn longest_names() -> impl Iterator<Item = String> {
    let rules: Value = serde_json::from_str(RULES).unwrap();
    let entries = rules["entries"].as_object().unwrap().values();
    let lists = entries.filter_map(|entry| entry["source"]["civilization"]["cities"].as_array());
    let mut names: Vec<_> = lists
        .flatten()
        .map(|name| name.as_str().unwrap().to_owned())
        .collect();
    names.sort_by_key(|name| std::cmp::Reverse(name.len()));
    names[0].insert_str(0, "New ");
    names.into_iter()
}

fn renamed(game: &Session, copy: &str) -> Session {
    let folder = fresh_folder(copy);
    fs::create_dir_all(&folder).unwrap();
    let path = folder.join("copy.json");
    game.save(&path).unwrap();
    let text = fs::read_to_string(&path).unwrap();
    let position = serde_json::to_value(game.world().position()).unwrap();
    let actors = position["actors"].as_array().unwrap().iter();
    let cities = actors.flat_map(|actor| actor["empire"]["cities"].as_array().unwrap());
    let (head, payload) = text.split_once("\"payload\":").unwrap();
    let mut payload = payload.strip_suffix('}').unwrap().to_owned();
    let cities: Vec<_> = cities.map(|city| city["name"].as_str().unwrap()).collect();
    let mut rename = |from: &str, to: &str| {
        for field in ["name", "foreign_city"] {
            let named = |name: &str| format!("\"{field}\":\"{name}\"");
            payload = payload.replace(&named(from), &named(to));
        }
    };
    for (index, name) in cities.iter().enumerate() {
        rename(name, &format!("city {index}"));
    }
    for (index, long) in longest_names().take(cities.len()).enumerate() {
        rename(&format!("city {index}"), &long);
    }
    let payload = RawValue::from_string(payload).unwrap();
    let (head, _) = head.split_once("\"checksum\":").unwrap();
    let checksum = sim::fingerprint(&payload);
    let text = format!("{head}\"checksum\":{checksum},\"payload\":{payload}}}");
    fs::write(&path, text).unwrap();
    Session::load(&path, RULES).unwrap()
}

fn assert_names_fit(table: &Table, names: &BTreeSet<String>, context: &str) {
    let texts = table.painted();
    let buttons = table.buttons();
    assert_eq!(overlapping(&texts), None, "{context}");
    let edge = table.app().projection().area.right();
    for (text, rect) in &texts {
        if !names.iter().any(|name| text.contains(name)) || rect.left() < edge {
            continue;
        }
        assert!(rect.right() <= LAPTOP.x - PANEL_MARGIN, "{context}: {text}");
        let button = buttons
            .iter()
            .find(|(_, over)| over.contains(rect.center()));
        if let Some((_, button)) = button {
            assert!(button.contains_rect(*rect), "{context}: {text}");
        }
    }
}

fn prompted(table: &Table) -> Option<String> {
    let mut buttons = table.buttons().into_iter();
    buttons.find_map(|(text, _)| Some(text.strip_prefix("Choose production: ")?.to_owned()))
}

#[test]
fn the_longest_names_fit_wherever_they_are_drawn() {
    let mut table = Table::open(fresh_folder("long-names"), LAPTOP);
    let mut prompts = BTreeSet::new();
    for (index, mut game) in games_every(20, "long-names-copy").into_iter().enumerate() {
        let cities = game.world().observe().cities;
        for city in cities.iter().map(|city| city.city) {
            let queue = Vec::new();
            game.play(HUMAN, &Order::SetProduction { city, queue })
                .unwrap();
        }
        let game = renamed(&game, &format!("long-names-{index}"));
        reopen(&mut table, &game);
        let cities = game.world().observe().cities;
        let names: BTreeSet<_> = cities.iter().map(|city| city.name.clone()).collect();
        assert!(names.iter().any(|name| name.starts_with("New ")));
        for city in &cities {
            let context = format!("round {} {}", game.world().round(), city.name);
            center_on(&mut table, city.at);
            table.key(Key::Escape);
            let written = banner(&table, city.at);
            assert!(written.contains(&city.name), "{context}: {written:?}");
            assert_names_fit(&table, &names, &format!("{context} on the map"));
            prompts.extend(prompted(&table));
            table.select(Hands::Keyboard, city.at, Selection::City(city.city));
            assert_names_fit(&table, &names, &format!("{context} opened"));
            prompts.extend(prompted(&table));
        }
    }
    let longest = longest_names().next().unwrap();
    assert!(prompts.contains(&longest), "{prompts:?}");
}
