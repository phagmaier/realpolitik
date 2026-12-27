use eframe::egui::{TextStyle, TextWrapMode, Ui, WidgetText};
use sim::{Barred, CityView, Hex};

use super::{network, overview, parts};
use crate::app::App;
use crate::changes;
use crate::desk::View;
use crate::network::WayToJoin;
use crate::sites::{Finds, GROWN, Land, Prospects, Weighed};
use crate::{theme, wording};

const FIGURE_GAP: f32 = 4.0;
const LINE_GAP: f32 = 2.0;
const ICON_RADIUS: f32 = 6.0;
const ICON_WIDTH: f32 = 2.0 * ICON_RADIUS + 2.0;

pub(super) fn show(app: &App, ui: &mut Ui) {
    let Some(Weighed { at, prospects }) = &app.weighed else {
        return;
    };
    let view = &app.view;
    let stands_there = app.selected_unit().is_some_and(|unit| unit.at == *at);
    let is_refused = stands_there && view.observation.map.blocked_sites.contains(at);
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = LINE_GAP;
        ui.spacing_mut().interact_size.y = overview::TIGHT_ROW;
        match prospects {
            Ok(_) if is_refused => {}
            Ok(prospects) => weigh(view, ui, prospects, app.sites.contains(at)),
            Err(barred) => {
                if let Some(reason) = refusal(view, *barred, *at) {
                    ui.label(theme::strong("No city here"));
                    ui.label(theme::quiet(reason));
                }
            }
        }
    });
}

fn refusal(view: &View, barred: Barred, at: Hex) -> Option<String> {
    match barred {
        Barred::Unexplored | Barred::Impassable => None,
        Barred::TooCloseTo(city) => Some(format!(
            "{} is {} away. Cities must be at least four hexes apart.",
            name_of_city(view, city),
            hexes(city.distance(at) as usize)
        )),
        Barred::ForeignLand(owner) => Some(format!(
            "The land belongs to {}, so a city of theirs is too close.",
            view.name_of(owner)
        )),
    }
}

fn weigh(view: &View, ui: &mut Ui, prospects: &Prospects, is_marked: bool) {
    ui.label(theme::strong("A city here"));
    figures(ui, "At first", &prospects.founded);
    figures(ui, &format!("With {GROWN} citizens"), &prospects.grown);
    let (mut good, bad, unknown) = reasons(view, prospects);
    if is_marked {
        good.insert(0, "Among the best sites you know".into());
    }
    for (sign, reasons) in [("+", good), ("−", bad), ("?", unknown)] {
        for reason in reasons {
            ui.label(theme::quiet(format!("{sign} {reason}")));
        }
    }
}

fn figures(ui: &mut Ui, when: &str, city: &CityView) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = LINE_GAP;
        ui.label(when);
        for figure in changes::left_over_in(city) {
            let words = figure.words();
            let amount = WidgetText::from(theme::strong(figure.amount));
            let amount = amount.into_galley(
                ui,
                Some(TextWrapMode::Extend),
                f32::INFINITY,
                TextStyle::Body,
            );
            let width = FIGURE_GAP + amount.size().x + LINE_GAP + ICON_WIDTH;
            if ui.available_size_before_wrap().x < width {
                ui.end_row();
            }
            ui.add_space(FIGURE_GAP);
            parts::named(ui.label(amount), &words);
            parts::icon(ui, figure.symbol, ICON_RADIUS, theme::INK);
        }
    });
}

type Reasons = (Vec<String>, Vec<String>, Vec<String>);

fn reasons(view: &View, prospects: &Prospects) -> Reasons {
    let (mut good, mut bad, mut unknown) = Reasons::default();
    let finds = finds(&prospects.finds);
    if !finds.is_empty() {
        good.push(format!("In reach: {}", finds.join(", ")));
    }
    let land = &prospects.land;
    if let Some((city, distance)) = prospects.nearest {
        let city = name_of_city(view, city);
        let away = format!("{city} is {} away", hexes(distance as usize));
        match crowding(land) {
            Some(crowding) => bad.push(format!("{away}: of {crowding}")),
            None => good.push(format!("{away}, and no city shares its land")),
        }
    } else if let Some(crowding) = crowding(land) {
        bad.push(format!("Of {crowding}"));
    }
    if let Some(to) = prospects.other_settler_to {
        bad.push(format!("Another settler is on its way to {to}"));
    }
    if let Some(way) = &prospects.way_to_capital {
        let capital = &view.observation.cities[0].name;
        match way {
            WayToJoin::Road {
                way,
                uncertain,
                needs_passage,
            } => {
                if way.unpaved.is_empty() {
                    good.push(format!("Road joins it to {capital} at once"));
                } else {
                    let work = network::road_work(view, way);
                    bad.push(format!("To join {capital}: {work}"));
                }
                for &owner in needs_passage {
                    let owner = view.name_of(owner);
                    bad.push(format!("Its road needs passage through {owner}"));
                }
                if *uncertain {
                    unknown.push("Part of the way for its road is out of sight".into());
                }
            }
            WayToJoin::Needs(id) => {
                let needed = wording::title(id);
                bad.push(format!("A road to {capital} needs {needed} first"));
            }
            WayToJoin::Unknown => {
                bad.push(format!("No way for a road to {capital} is known"));
            }
        }
    }
    unknown.extend(gaps(land));
    if let Some(owner) = prospects.hidden_city_of {
        let owner = view.name_of(owner);
        unknown.push(format!(
            "{owner} holds land nearby. A city you have not seen may be too close"
        ));
    }
    (good, bad, unknown)
}

fn finds(finds: &Finds) -> Vec<String> {
    let resources = finds.resources.iter().map(|(resource, count)| {
        let name = wording::name(resource.id());
        let count = match count {
            1 => String::new(),
            count => format!("{count} "),
        };
        let is_new = finds.new_luxuries.contains(resource);
        let new = if is_new { "new " } else { "" };
        format!("{count}{new}{name}")
    });
    let wonders = finds.wonders.iter();
    let wonders = wonders.map(|wonder| wording::place(wonder.id()));
    wonders.chain(resources).collect()
}

fn crowding(land: &Land) -> Option<String> {
    let taken = (land.taken > 0).then(|| format!("{} taken", land.taken));
    let shared = (land.shared > 0).then(|| format!("{} shared with other cities", land.shared));
    let parts: Vec<_> = taken.into_iter().chain(shared).collect();
    let all = land.hexes;
    (!parts.is_empty()).then(|| format!("{all} hexes in reach, {}", parts.join(" and ")))
}

fn gaps(land: &Land) -> Option<String> {
    let unexplored = (land.unexplored > 0).then(|| format!("{} unexplored", land.unexplored));
    let unseen = (land.out_of_sight > 0).then(|| format!("{} out of sight", land.out_of_sight));
    let parts: Vec<_> = unexplored.into_iter().chain(unseen).collect();
    let all = land.hexes;
    (!parts.is_empty()).then(|| format!("Of {all} hexes in reach, {}", parts.join(" and ")))
}

fn name_of_city(view: &View, at: Hex) -> &str {
    let mut own = view.observation.cities.iter();
    let own = own.find(|city| city.at == at).map(|city| &city.name);
    let foreign = || view.observation.map.tiles.get(&at)?.foreign_city.as_ref();
    own.or_else(foreign).map_or("A city", String::as_str)
}

fn hexes(count: usize) -> String {
    match count {
        1 => "1 hex".into(),
        count => format!("{count} hexes"),
    }
}
