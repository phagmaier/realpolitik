use std::fs;

use serde_json::Value;
use serde_json::value::RawValue;
use session::Session;

use crate::table::{RULES, fresh_folder};

const SHIPPED_RULES: &str = include_str!("../../../../content/rules.json");

pub fn longest_names() -> impl Iterator<Item = String> {
    let rules: Value = serde_json::from_str(SHIPPED_RULES).unwrap();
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

pub fn edited(
    game: &Session,
    rules: &str,
    copy: &str,
    edit: impl FnOnce(&mut String),
) -> Result<Session, String> {
    let folder = fresh_folder(copy);
    fs::create_dir_all(&folder).unwrap();
    let path = folder.join("copy.json");
    game.save(&path).unwrap();
    let text = fs::read_to_string(&path).unwrap();
    let (head, payload) = text.split_once("\"payload\":").unwrap();
    let mut payload = payload.strip_suffix('}').unwrap().to_owned();
    edit(&mut payload);
    let payload = RawValue::from_string(payload).unwrap();
    let (head, _) = head.split_once("\"checksum\":").unwrap();
    let checksum = sim::fingerprint(&payload);
    let text = format!("{head}\"checksum\":{checksum},\"payload\":{payload}}}");
    fs::write(&path, text).unwrap();
    let edited = Session::load(&path, rules);
    fs::remove_dir_all(folder).unwrap();
    edited
}

pub fn renamed(game: &Session, copy: &str) -> Session {
    let position = serde_json::to_value(game.world().position()).unwrap();
    let actors = position["actors"].as_array().unwrap().iter();
    let cities = actors.flat_map(|actor| actor["empire"]["cities"].as_array().unwrap());
    let cities: Vec<_> = cities.map(|city| city["name"].as_str().unwrap()).collect();
    let rename = |payload: &mut String, from: &str, to: &str| {
        for field in ["name", "foreign_city"] {
            let named = |name: &str| format!("\"{field}\":\"{name}\"");
            *payload = payload.replace(&named(from), &named(to));
        }
    };
    let renamed = edited(game, RULES, copy, |payload| {
        for (index, name) in cities.iter().enumerate() {
            rename(payload, name, &format!("city {index}"));
        }
        for (index, long) in longest_names().take(cities.len()).enumerate() {
            rename(payload, &format!("city {index}"), &long);
        }
    });
    renamed.unwrap()
}
