//! Choose a module for each construction yard group in the existing command grid.
//! The world order is the ordinary build order for the authored combination.

use std::collections::BTreeSet;

use sta_content::{ContentDb, TechState, UnitDef, modules::BuildModules};
use sta_sim::{EntityId, UnitView};

use crate::ui::i18n::{tooltip_key, tr, trf};
use super::{Act, BACK_CELL, Button, CANCEL_CELL, HudFeed, Look, Page, build_item_buttons, builder, button, tech_state};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModulePage {
    yard: EntityId,
    group: i32,
    selected: u64,
}

fn catalogue(feed: &HudFeed) -> Option<(&ContentDb, &UnitView, &UnitDef, &BuildModules)> {
    let db = feed.content.as_deref()?;
    let yard = builder(feed).filter(|yard| yard.owner == feed.player)?;
    let definition = db.unit(yard.def)?;
    Some((db, yard, definition, db.build_modules(definition)?))
}

pub(in crate::ui::hud) fn open_build_page(feed: &HudFeed) -> Page {
    catalogue(feed).and_then(|(_, yard, _, modules)| {
        Some(Page::Modules(ModulePage { yard: yard.id, group: modules.slots().iter().map(|slot| slot.group).min()?, selected: 0 }))
    }).unwrap_or(Page::Build)
}

pub(in crate::ui::hud) fn module_page_current(feed: &HudFeed, page: ModulePage) -> bool {
    catalogue(feed).is_some_and(|(_, yard, _, _)| yard.id == page.yard)
}

pub(super) fn buttons(feed: &HudFeed, page: ModulePage, capacity: usize) -> Vec<Button> {
    const PREV: usize = 7;
    const NEXT: usize = 8;
    const BUILD: usize = 10;

    let mut out = vec![button(BACK_CELL, &tr("Back"), Act::Back, &tooltip_key("Close module configuration"))];
    let Some((db, yard, definition, modules)) = catalogue(feed).filter(|(_, yard, _, _)| yard.id == page.yard) else { return out };
    let groups: Vec<_> = modules.slots().iter().map(|slot| slot.group).collect::<BTreeSet<_>>().into_iter().collect();
    let Ok(pos) = groups.binary_search(&page.group) else { return out };
    let holdings = tech_state(feed, db, &definition.race, feed.player);
    let unlocked = |tech: &str| holdings.count(tech) > 0;
    let cells = (0..capacity).filter(|&cell| ![CANCEL_CELL, BACK_CELL, PREV, NEXT, BUILD].contains(&cell));
    for (cell, (index, slot)) in cells.zip(modules.slots().iter().enumerate().filter(|(_, slot)| slot.group == page.group)) {
        out.push(module_button(cell, page, modules, index, slot, unlocked));
    }
    for (cell, label, neighbor) in [(PREV, "Previous slot", pos.checked_sub(1)), (NEXT, "Next slot", (pos + 1 < groups.len()).then_some(pos + 1))] {
        if let Some(other) = neighbor {
            out.push(button(cell, &tr(label), Act::ConfigureModules(ModulePage { group: groups[other], ..page }),
                &trf("Configure module slot {0} of {1}", &[&(other + 1), &groups.len()])));
        }
    }
    if let Some(what) = modules.product(page.selected, unlocked)
        && let Some((_, mut item)) = build_item_buttons(feed, yard).into_iter().find(|(_, item)| matches!(item.act, Act::Build { what: key, .. } if key == what))
    {
        item.cell = BUILD;
        out.push(item);
    }
    out.push(button(CANCEL_CELL, &tr("Cancel"), Act::Cancel(yard.id), &tooltip_key("Cancel construction")));
    out.sort_unstable_by_key(|button| button.cell);
    out
}

fn module_button(
    cell: usize, page: ModulePage, modules: &BuildModules, index: usize,
    slot: &sta_content::modules::ModuleSlot, unlocked: impl Fn(&str) -> bool,
) -> Button {
    let next = modules.select(page.selected, index, unlocked);
    let selected = page.selected & (1 << index) != 0;
    let kind = char::from(slot.kind.to_ascii_uppercase());
    let label = if selected { format!("{kind} selected") } else { format!("Module {kind}") };
    let mut item = button(cell, &label, Act::ConfigureModules(ModulePage {
        group: slot.group, selected: next.unwrap_or(page.selected), ..page
    }), slot.tooltip.as_deref().unwrap_or(&label));
    item.look = if next.is_some() { Look::Ready } else { Look::Locked };
    item.sprite_names = slot.sprite.iter().cloned().collect();
    item.keep_label = selected;
    item
}

/// When the module catalogue has rectangles, its rows are shown together at their authored coordinates.
pub(in crate::ui::hud) fn authored_buttons(feed: &HudFeed, page: ModulePage) -> Option<Vec<([i32; 4], Button)>> {
    let (db, _, definition, modules) = catalogue(feed).filter(|(_, yard, _, _)| yard.id == page.yard)?;
    let holdings = tech_state(feed, db, &definition.race, feed.player);
    let unlocked = |tech: &str| holdings.count(tech) > 0;
    modules.slots().iter().enumerate().map(|(index, slot)| {
        Some((slot.rect?, module_button(index, page, modules, index, slot, unlocked)))
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use sta_content::{MapDef, Overrides, Profile};
    use sta_core::{Fixed, PlayerId, TeamId, Vec3};
    use sta_sim::{Sim, WorldSource, command::{CommandKind, Order}, setup::{Control, GameOptions, GameSetup, PlayerSetup}};
    use std::sync::Arc;

    #[test]
    fn module_page_queues_only_the_selected_combination() {
        let fixtures = [
            ("yard", "classLabel = \"buildyard\"\nmaxHealth = 100\nbuilder_ship = 1\nmoduleConf = \"choices\"\nbuildItem0 = \"scout\""),
            ("scout", "classLabel = \"craft\"\nmaxHealth = 100"),
            ("choices", "numberOfModules = 2\nModule0Type = \"a\"\nModule0Group = 0\nModule1Type = \"b\"\nModule1Group = 1\naTypeAllowed = 1\nbTypeAllowed = 1\nbuildItem0code = \"ba\""),
        ];
        let stems: Vec<_> = fixtures.iter().map(|(name, _)| (*name).to_string()).collect();
        let (db, _) = sta_content::odf::load_with(Profile::FleetOps4, &Overrides::default(), &stems, &mut |name, _| {
            fixtures.iter().find(|(candidate, _)| *candidate == name.trim_end_matches(".odf")).map(|(_, text)| (*text).to_owned())
        }).unwrap();
        let db = Arc::new(db);
        let player = PlayerId(0);
        let mut sim = Sim::from_setup(&GameSetup { seed: 1, content: Arc::clone(&db), map: Arc::new(MapDef::empty()),
            players: vec![PlayerSetup { id: player, team: TeamId(0), race: "fixture".into(), control: Control::Human }], options: GameOptions::default() });
        let yard = sim.spawn_def(db.key("yard").unwrap(), player, Vec3::ZERO, (Fixed::ZERO, Fixed::ONE)).unwrap();
        let feed = HudFeed { player, selected: vec![yard], view: sim.view(), content: Some(Arc::clone(&db)), ..Default::default() };
        let Page::Modules(first) = open_build_page(&feed) else { panic!("module picker did not open") };
        let cells = buttons(&feed, first, 15);
        assert!(!cells.iter().any(|button| matches!(button.act, Act::Build { .. })));
        let Act::ConfigureModules(selected) = cells[0].act else { panic!("missing first slot") };
        let cells = buttons(&feed, selected, 15);
        let Act::ConfigureModules(second) = cells.iter().find(|button| button.label == "NEXT SLOT").unwrap().act else {
            panic!("next slot did not open")
        };
        let cells = buttons(&feed, second, 15);
        let Act::ConfigureModules(complete) = cells[0].act else { panic!("missing second slot") };
        let cells = buttons(&feed, complete, 15);
        let action = cells.iter().find(|button| matches!(button.act, Act::Build { .. })).unwrap();
        assert!(matches!(super::super::command(&feed, &action.act), Some((CommandKind::Order(Order::Build { builder, what, at: None }), _)) if builder == yard && db.name(what) == Some("scout")));
    }
}
