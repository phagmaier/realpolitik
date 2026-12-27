use sim::{
    Amount, Cause, Climate, Condition, Count, Effect, Feature, Granted, Kind, Quantity, Refusal,
    Stat, Terrain, TileDefinition, UnitKind, Yield,
};

use crate::app::Walk;

pub(crate) const ONLY_BUILDINGS_TAKE_GOLD: &str =
    "Gold can only be invested in a building in the queue.";

pub(crate) fn name(id: &str) -> String {
    id.replace('_', " ")
}

pub(crate) fn title(id: &str) -> String {
    capitalized(&name(id))
}

pub(crate) fn place(id: &str) -> String {
    let words = id.split('_').map(capitalized);
    words.collect::<Vec<_>>().join(" ")
}

pub(crate) fn one(id: &str) -> String {
    let article = if id.starts_with(['a', 'e', 'i', 'o', 'u']) {
        "an"
    } else {
        "a"
    };
    format!("{article} {}", name(id))
}

pub(crate) fn unlocks(book: &sim::Rulebook, id: &str) -> String {
    book.unlocks(id)
        .map(|unlocked| match unlocked {
            sim::Unlocked::Building(id) => title(id),
            sim::Unlocked::Improvement(improvement) => title(improvement.id()),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

pub(crate) fn capitalized(text: &str) -> String {
    let mut letters = text.chars();
    match letters.next() {
        Some(first) => first.to_uppercase().chain(letters).collect(),
        None => String::new(),
    }
}

pub(crate) fn amount(quantity: Quantity) -> String {
    let hundredths = quantity.hundredths();
    let sign = if hundredths < 0 { "−" } else { "" };
    let size = hundredths.unsigned_abs();
    if size.is_multiple_of(100) {
        format!("{sign}{}", size / 100)
    } else {
        format!("{sign}{}.{:02}", size / 100, size % 100)
    }
}

pub(crate) fn signed(quantity: Quantity) -> String {
    let text = amount(quantity);
    if quantity.hundredths() < 0 {
        text
    } else {
        format!("+{text}")
    }
}

pub(crate) fn share(stored: Quantity, goal: Quantity) -> f32 {
    let share = stored.hundredths() as f32 / goal.hundredths().max(1) as f32;
    share.clamp(0.0, 1.0)
}

pub(crate) fn turns(count: impl Into<i128>) -> String {
    match count.into() {
        1 => "1 turn".into(),
        n => format!("{n} turns"),
    }
}

pub(crate) fn turns_left(walk: &Walk) -> String {
    let ways = walk.ways.as_ref();
    let Some((ways, count)) = ways.and_then(|ways| Some((ways, ways.turns(walk.to)?))) else {
        return "No known way now".into();
    };
    let count = turns(count.max(1));
    if ways.is_uncertain(walk.to) {
        format!("Maybe {count}")
    } else {
        count
    }
}

pub(crate) fn citizens(count: u32) -> String {
    match count {
        1 => "1 citizen".into(),
        n => format!("{n} citizens"),
    }
}

pub(crate) fn estimate(count: Option<i128>) -> String {
    count.map_or_else(|| "stalled".into(), turns)
}

pub(crate) fn unit(kind: UnitKind) -> &'static str {
    match kind {
        UnitKind::Scout => "Scout",
        UnitKind::Warrior => "Warrior",
        UnitKind::Swordsman => "Swordsman",
        UnitKind::Settler => "Settler",
        UnitKind::Worker => "Worker",
    }
}

pub(crate) fn terrain(terrain: Terrain) -> &'static str {
    match terrain {
        Terrain::Plain => "Plain",
        Terrain::Hill => "Hill",
        Terrain::Woodland => "Woodland",
        Terrain::Mountain => "Mountain",
        Terrain::Coast => "Coast",
    }
}

pub(crate) fn land(tile: &TileDefinition) -> String {
    let climate = match tile.climate {
        Climate::Temperate => "",
        Climate::Tropical => "tropical ",
        Climate::Steppe => "steppe ",
        Climate::Desert => "desert ",
        Climate::Cold => "cold ",
    };
    let ground = match tile.feature {
        None => terrain(tile.terrain),
        Some(Feature::Marsh) => "Marsh",
        Some(Feature::Floodplain) => "Floodplain",
        Some(Feature::Oasis) => "Oasis",
    };
    capitalized(&format!("{climate}{}", ground.to_lowercase()))
}

pub(crate) fn yield_name(kind: Yield) -> &'static str {
    match kind {
        Yield::Food => "food",
        Yield::Production => "production",
        Yield::Gold => "gold",
        Yield::Science => "science",
        Yield::Culture => "culture",
    }
}

pub(crate) fn cause(cause: Cause) -> &'static str {
    match cause {
        Cause::Starvation => "starvation",
        Cause::Isolation => "isolation",
        Cause::Distress => "distress",
        Cause::Poverty => "poverty",
        Cause::Illiteracy => "illiteracy",
        Cause::Boredom => "boredom",
    }
}

pub(crate) fn effect(effect: &Effect, converts: bool) -> String {
    let main = match (&effect.kind, effect.amount) {
        (Kind::Yield(gain), Amount::Percent(share)) if converts => {
            format!(
                "Turns {share}% of production into {} while queued first",
                yield_name(*gain)
            )
        }
        (Kind::Yield(gain), Amount::Flat(n)) => format!("+{n} {}", yield_name(*gain)),
        (Kind::Yield(gain), Amount::Percent(n)) => format!("+{n}% {}", yield_name(*gain)),
        (Kind::Grant(Granted::Worker), Amount::Flat(1)) => {
            "One free worker, once per empire".into()
        }
        (Kind::Grant(Granted::Worker), Amount::Flat(n) | Amount::Percent(n)) => {
            format!("{n} free workers, once per empire")
        }
        (Kind::Grant(Granted::Citizen), Amount::Flat(n) | Amount::Percent(n)) => {
            format!("{} for the capital", citizens(u32::from(n)))
        }
        (Kind::Pay(gain), Amount::Flat(n) | Amount::Percent(n)) => {
            format!("{n} {}", yield_name(*gain))
        }
        (Kind::Chart, Amount::Flat(n) | Amount::Percent(n)) => {
            format!("a map of the land within {n} hexes")
        }
        (Kind::Unlock(id), _) => format!("Allows {}", title(id)),
        (Kind::Stat(Stat::Happiness), Amount::Flat(n) | Amount::Percent(n)) => {
            format!("{n} more happy")
        }
        (Kind::Stat(Stat::Growth), Amount::Flat(n) | Amount::Percent(n)) => {
            format!("grows {n}% faster")
        }
        (Kind::Stat(Stat::Ease(cause)), Amount::Flat(n) | Amount::Percent(n)) => {
            format!("{n} fewer unhappy from {}", self::cause(*cause))
        }
    };
    let per = match effect.per {
        Some(Count::WorkedImprovement(counted)) => {
            format!(" for each worked {}", name(counted.id()))
        }
        Some(Count::Citizens(group)) => format!(" for every {group} citizens"),
        None => String::new(),
    };
    let conditions: String = effect
        .conditions
        .iter()
        .map(|condition| match condition {
            Condition::Building(id) => format!(" with {}", title(id)),
            Condition::GoldenAge => " during a golden age".into(),
        })
        .collect();
    format!("{main}{per}{conditions}")
}

pub(crate) fn holds_up(reason: &Refusal) -> String {
    match reason {
        Refusal::TooSmall => "needs four citizens".into(),
        Refusal::NoResource(resource) => format!("is short of {}", name(resource.id())),
        other => format!("waits: {other}"),
    }
}

pub(crate) fn refusal(refusal: &Refusal) -> String {
    let text = match refusal {
        Refusal::Locked(id) => format!("needs {}", title(id)),
        Refusal::AlreadyBuilt(id) => format!("{} is already built here", title(id)),
        Refusal::QueuedTwice(id) => format!("{} is already in the queue", title(id)),
        Refusal::NeverFinishes(id) => format!("{} never finishes, so queue it last", title(id)),
        Refusal::TooSmall => "needs four citizens".into(),
        Refusal::NoResource(resource) => format!("no {} to spare here", name(resource.id())),
        Refusal::InsufficientGold => "not enough gold".into(),
        Refusal::NotForSale(id) => format!("gold cannot buy {}", title(id)),
        Refusal::NoRoom(kind) => {
            format!("no free hex for a new {}", unit(*kind).to_lowercase())
        }
        Refusal::NoBuildingQueued(_) => return ONLY_BUILDINGS_TAKE_GOLD.into(),
        Refusal::InvestedBefore(id) => format!("gold is already invested in {}", title(id)),
        Refusal::NearlyDone(id) => format!("{} is nearly done", title(id)),
        other => other.to_string(),
    };
    format!("{}.", capitalized(&text))
}
