//! Choose a module for each construction yard group in the existing command grid.
//! The world order is the ordinary build order for the authored combination.

use std::collections::BTreeSet;

use sta_content::{ContentDb, UnitDef, modules::BuildModules};
use sta_sim::{EntityId, UnitView};

use crate::shared::i18n::{tooltip_key, tr, trf};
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

pub(super) fn buttons(feed: &HudFeed, page: ModulePage, capacity: usize, stock: bool) -> Vec<Button> {
    const PREV: usize = 7;
    const NEXT: usize = 8;
    const BUILD: usize = 10;

    let mut out = vec![button(BACK_CELL, &tr("Back"), Act::Back, &tooltip_key("Close module configuration"))];
    let Some((db, yard, definition, modules)) = catalogue(feed).filter(|(_, yard, _, _)| yard.id == page.yard) else { return out };
    // Stock draws each valid rectangle independently. Only page through groups with
    // remaining grid choices. A click on a positioned button may select a group
    // with no grid choices, including the first group when the picker opens.
    let grid = || modules.slots().iter().enumerate().filter(|(_, slot)| !stock || slot.rect.is_none());
    let groups: Vec<_> = grid().map(|(_, slot)| slot.group).collect::<BTreeSet<_>>().into_iter().collect();
    let pos = groups.binary_search(&page.group).unwrap_or(0);
    let holdings = tech_state(feed, db, &definition.race, feed.player);
    let missing = |slot: &sta_content::modules::ModuleSlot| slot.missing_technology(db, &holdings);
    let cells = (0..capacity).filter(|&cell| ![CANCEL_CELL, BACK_CELL, PREV, NEXT, BUILD].contains(&cell));
    for (cell, (index, slot)) in cells.zip(grid().filter(|(_, slot)| groups.get(pos) == Some(&slot.group))) {
        out.push(module_button(cell, page, modules, index, slot, missing, &feed.texts));
    }
    for (cell, label, neighbor) in [(PREV, "Previous slot", pos.checked_sub(1)), (NEXT, "Next slot", (pos + 1 < groups.len()).then_some(pos + 1))] {
        if let Some(other) = neighbor {
            out.push(button(cell, &tr(label), Act::ConfigureModules(ModulePage { group: groups[other], ..page }),
                &trf("Configure module slot {0} of {1}", &[&(other + 1), &groups.len()])));
        }
    }
    if let Some(what) = modules.product(page.selected, |slot| missing(slot).is_none())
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
    slot: &sta_content::modules::ModuleSlot, missing: impl Fn(&sta_content::modules::ModuleSlot) -> Option<String>,
    texts: &sta_content::strings::StringTable,
) -> Button {
    let next = modules.select(page.selected, index, |slot| missing(slot).is_none());
    let selected = page.selected & (1 << index) != 0;
    let kind = char::from(slot.kind.to_ascii_uppercase());
    let label = if selected { format!("{kind} selected") } else { format!("Module {kind}") };
    let base = slot.tooltip.as_deref().map_or(label.as_str(), |key| texts.get_or_key(key));
    let tooltip = missing(slot).map_or_else(|| base.to_owned(), |why| format!("{base}\nRequires: {why}"));
    let mut item = button(cell, &label, Act::ConfigureModules(ModulePage {
        group: slot.group, selected: next.unwrap_or(page.selected), ..page
    }), &tooltip);
    item.look = if next.is_some() { Look::Ready } else { Look::Locked };
    item.sprite_names = slot.sprite.iter().cloned().collect();
    item.keep_label = selected;
    item
}

/// Positioned buttons stay visible across all fallback groups. Retain the original
/// slot indices for selection masks, including gaps in the rectangle list.
pub(in crate::ui::hud) fn authored_buttons(feed: &HudFeed, page: ModulePage) -> Vec<([i32; 4], Button)> {
    let Some((db, _, definition, modules)) = catalogue(feed).filter(|(_, yard, _, _)| yard.id == page.yard) else { return Vec::new() };
    let holdings = tech_state(feed, db, &definition.race, feed.player);
    let missing = |slot: &sta_content::modules::ModuleSlot| slot.missing_technology(db, &holdings);
    modules.slots().iter().enumerate().filter_map(|(index, slot)| {
        Some((slot.rect?, module_button(index, page, modules, index, slot, missing, &feed.texts)))
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use sta_content::{MapDef, Overrides, Profile};
    use sta_core::{Fixed, PlayerId, TeamId, Vec3};
    use sta_sim::{Sim, WorldSource, command::{CommandKind, Order}, setup::{Control, GameOptions, GameSetup, PlayerSetup}};
    use std::sync::Arc;

    const CHOICES: &str = "numberOfModules = 2\nModule0Type = \"a\"\nModule0Group = 0\nModule0ButtonTooltip = \"TRIAL_KEY\"\nModule0ButtonRect = \"10 20 30 40\"\nModule1ButtonTooltip = \"Untranslated text\"\nModule1ButtonRect = \"55 20 30 40\"\nModule0TechnologyEntry = \"first_slot\"\nModule1Type = \"b\"\nModule1Group = 1\naTypeAllowed = 1\nbTypeAllowed = 1\nbuildItem0code = \"ba\"";

    fn setup(profile: Profile, choices: &str) -> (HudFeed, Sim) {
        let fixtures = [
            ("yard", "classLabel = \"buildyard\"\nmaxHealth = 100\nbuilder_ship = 1\nmoduleConf = \"choices\"\nbuildItem0 = \"scout\""),
            ("scout", "classLabel = \"craft\"\nmaxHealth = 100"),
            ("relay", "classLabel = \"research\"\nmaxHealth = 100\nunitName = \"Relay Station\""),
            ("choices", choices),
        ];
        let stems: Vec<_> = fixtures.iter().map(|(name, _)| (*name).to_string()).collect();
        let (db, _) = sta_content::odf::load_with(profile, &Overrides::default(), &stems, &mut |name, _| {
            fixtures.iter().find(|(candidate, _)| *candidate == name.trim_end_matches(".odf")).map(|(_, text)| (*text).to_owned())
        }).unwrap();
        let (tree, warnings) = sta_content::TechTree::parse("tech.xml", r#"<techtree>
            <object ODF="scout"/>
            <object MODULE="first_slot"><requirement><obj>relay</obj></requirement></object>
        </techtree>"#);
        assert!(warnings.is_empty(), "{warnings:?}");
        let rules = db.rules().clone().with_a2fo_module_technology(true);
        let db = Arc::new(db.with_rules(rules).with_tech_tree(tree));
        let player = PlayerId(0);
        let mut sim = Sim::from_setup(&GameSetup { seed: 1, content: Arc::clone(&db), map: Arc::new(MapDef::empty()),
            players: vec![PlayerSetup { id: player, team: TeamId(0), race: "fixture".into(), control: Control::Human }], options: GameOptions::default() });
        let yard = sim.spawn_def(db.key("yard").unwrap(), player, Vec3::ZERO, (Fixed::ZERO, Fixed::ONE)).unwrap();
        let mut feed = HudFeed { player, selected: vec![yard], view: sim.view(), content: Some(Arc::clone(&db)), ..Default::default() };
        feed.texts = Arc::new(sta_content::strings::StringTable::parse(r#"{ "TRIAL_KEY", "Extra storage" }"#));
        (feed, sim)
    }

    #[test]
    fn module_page_queues_only_the_selected_combination() {
        let (mut feed, mut sim) = setup(Profile::FleetOps4, CHOICES);
        let db = feed.content.as_ref().unwrap();
        let player = feed.player;
        let yard = feed.selected[0];
        let Page::Modules(first) = open_build_page(&feed) else { panic!("module picker did not open") };
        let cells = buttons(&feed, first, 15, false);
        assert_eq!(cells[0].look, Look::Locked);
        assert_eq!(cells[0].tip, "Extra storage\nRequires: Relay Station");
        let authored = authored_buttons(&feed, first);
        assert_eq!(authored[0].1.tip, cells[0].tip);
        assert_eq!(authored[1].1.tip, "Untranslated text");
        assert!(!cells.iter().any(|button| matches!(button.act, Act::Build { .. })));
        sim.spawn_def(db.key("relay").unwrap(), player, Vec3::ZERO, (Fixed::ZERO, Fixed::ONE)).unwrap();
        feed.view = sim.view();
        let cells = buttons(&feed, first, 15, false);
        assert_eq!(cells[0].look, Look::Ready);
        assert_eq!(cells[0].tip, "Extra storage");
        let Act::ConfigureModules(selected) = cells[0].act else { panic!("missing first slot") };
        let cells = buttons(&feed, selected, 15, false);
        let Act::ConfigureModules(second) = cells.iter().find(|button| button.label == "NEXT SLOT").unwrap().act else {
            panic!("next slot did not open")
        };
        let cells = buttons(&feed, second, 15, false);
        let Act::ConfigureModules(complete) = cells[0].act else { panic!("missing second slot") };
        let cells = buttons(&feed, complete, 15, false);
        let action = cells.iter().find(|button| matches!(button.act, Act::Build { .. })).unwrap();
        assert!(matches!(super::super::command(&feed, &action.act), Some((CommandKind::Order(Order::Build { builder, what, at: None }), _)) if builder == yard && db.name(what) == Some("scout")));
    }

    #[test]
    fn stock_module_rectangles_and_grid_choices_share_the_original_selection_mask() {
        let choices = CHOICES.replace("Module1ButtonRect = \"55 20 30 40\"", "Module1ButtonRect = \"55 20 0 40\"");
        for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            let (feed, _) = setup(profile, &choices);
            let Page::Modules(first) = open_build_page(&feed) else { panic!("no picker for {profile:?}") };
            let placed = authored_buttons(&feed, first);
            assert_eq!(placed.len(), 1);
            assert_eq!(placed[0].0, [10, 20, 30, 40]);
            assert_eq!(placed[0].1.look, Look::Locked);
            assert_eq!(placed[0].1.tip, "Extra storage\nRequires: Relay Station");
            let grid = super::super::stock_grid(&feed, Page::Modules(first));
            let mut choices = grid.iter().filter(|b| matches!(b.act, Act::ConfigureModules(_)));
            let fallback = choices.next().unwrap();
            assert_eq!(fallback.tip, "Untranslated text");
            assert!(choices.next().is_none(), "no duplicate or empty group navigation");
            let Act::ConfigureModules(next) = fallback.act else { unreachable!() };
            assert_eq!(next.selected, 2, "the second slot stays bit 1");
            assert!(buttons(&feed, next, 15, true)[0].keep_label);
            assert_eq!(authored_buttons(&feed, next)[0].0, placed[0].0);
            assert_eq!(buttons(&feed, first, 15, false)[0].tip, placed[0].1.tip, "ordinary grid retains both groups");
        }
    }

    #[test]
    fn stock_grid_pages_only_unpositioned_groups_and_keeps_build_controls() {
        let (feed, _) = setup(Profile::Fo4, CHOICES);
        let Page::Modules(page) = open_build_page(&feed) else { panic!("no picker") };
        let grid = buttons(&feed, page, 15, true);
        assert_eq!(authored_buttons(&feed, page).len(), 2);
        assert!(grid.iter().all(|item| matches!(item.act, Act::Back | Act::Cancel(_))));
        let choices = CHOICES.replace("numberOfModules = 2", "numberOfModules = 3\nModule2Type = \"c\"\nModule2Group = 2")
            .replace("Module0ButtonRect = \"10 20 30 40\"", "");
        let (feed, _) = setup(Profile::Fo4, &choices);
        let Page::Modules(page) = open_build_page(&feed) else { panic!("no picker") };
        let placed = authored_buttons(&feed, page);
        assert_eq!(placed.len(), 1);
        assert_eq!(placed[0].0, [55, 20, 30, 40]);
        let Act::ConfigureModules(selected) = placed[0].1.act else { panic!("second slot not selectable") };
        assert_eq!(selected.selected, 2);
        let grid = buttons(&feed, selected, 15, true);
        let Act::ConfigureModules(next) = grid.iter().find(|b| b.label == "NEXT SLOT").unwrap().act else { panic!("missing next") };
        assert_eq!((next.group, next.selected), (2, 2));
        assert!(authored_buttons(&feed, next)[0].1.keep_label);
        let grid = buttons(&feed, next, 15, true);
        let Act::ConfigureModules(last) = grid[0].act else { panic!("third slot not selectable") };
        assert_eq!(last.selected, 6);
    }
}
