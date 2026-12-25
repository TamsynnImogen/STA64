//! The command grid: the buttons of the page the selection shows.

use sta_content::UnitDef;
use sta_sim::movement::{FORM_COLUMN, FORM_LINE, FORM_WEDGE};
use sta_sim::{EntityId, UnitView};

use super::build_page::{build_enabled, build_item_buttons, builder};
use super::messages::{communications, vessel_log_grid};
use super::super::commands;
use super::super::layout::{GRID_COLS, GRID_ROWS};
use super::{Act, BACK_CELL, Button, CANCEL_CELL, HudFeed, Look, Page, TargetMode, button, module_yard};
use crate::shared::i18n::{tooltip_key, tr, trf};

/// Live state of the shared point-defence slot. A mixed selection keeps its
/// per-unit toggle behaviour: the button reports the mixture rather than
/// claiming every unit is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PointDefenceState {
    Off,
    On,
    Mixed,
}

/// Whether this selection can send the point-defence toggle, and what it shows.
/// The sim initializes an absent energy row to the unit's authored pool before
/// handling a special order, so use that same initial value here.
pub(super) fn point_defence_state(feed: &HudFeed, members: &[(EntityId, u8)]) -> Option<(PointDefenceState, bool)> {
    let db = feed.content.as_deref()?;
    let mut on = 0;
    let mut total = 0;
    let mut ready = false;
    for &(id, slot) in members {
        let unit = feed.view.unit(id)?;
        let def = db.unit(unit.def)?;
        let (kind, weapon) = sta_sim::specials::specials_of(db, def).nth(slot as usize)?;
        if kind != sta_sim::specials::SpecialKind::PointDefence { return None; }
        let active = feed.view.point_defence_on(unit.id, slot);
        on += usize::from(active);
        total += 1;
        let energy = unit.energy.map(|pool| pool[0])
            .or_else(|| sta_sim::specials::energy_def(def).map(|pool| pool.max));
        ready |= active || if weapon.a1_special.is_some() {
            sta_sim::specials::a1_special_ready(&feed.view, db, unit.id, slot)
        } else {
            sta_sim::specials::point_defence_has_energy(db, weapon, energy)
        };
    }
    if total == 0 { return None; }
    let state = if on == 0 { PointDefenceState::Off }
        else if on == total { PointDefenceState::On }
        else { PointDefenceState::Mixed };
    Some((state, ready))
}

/// The cells of the grid for the selection.
///
/// Top page: Build (Q) when a builder is selected; Stop (S) and the three
/// formations (D F G) for own units; nothing for an enemy or nothing selected.
/// Build page: the builder's list fills the cells but cancel (T) and back (G).
pub fn grid(feed: &HudFeed, page: Page) -> Vec<Button> {
    grid_with_capacity(feed, page, GRID_COLS * GRID_ROWS)
}

/// Shared action construction with a presentation-specific build capacity.
/// Stock palettes page the full list; the LCARS wrapper preserves its 15 cells.
pub(in crate::ui::hud) fn grid_with_capacity(feed: &HudFeed, page: Page, capacity: usize) -> Vec<Button> {
    grid_with(feed, page, capacity, false)
}

/// The grid of the stock palette (Armada II and the mod family's stock HUD; Armada I has its own): the full build list and
/// the menu button rules measured on the original (`stock`, see [`grid_with`]).
pub(in crate::ui::hud) fn stock_grid(feed: &HudFeed, page: Page) -> Vec<Button> {
    grid_with(feed, page, usize::MAX, true)
}

/// The grid; `stock` is the stock palette, which follows the original's menu buttons where a frame of it measured
/// them: a class with several menu flags shows ONE menu button, Evolve before Research before Build; the Build button
/// with several builders selected is drawn greyed, not hidden (measured, frame, modded bench, one launch, stock
/// Armada II data). The mod family's stock HUD takes the same rules (INTERIM, not measured for that profile: the rule it
/// replaces was an unmeasured reading that the frames contradicted, and no reading exists for that family). Every other
/// HUD keeps its own rules.
fn grid_with(feed: &HudFeed, page: Page, capacity: usize, stock: bool) -> Vec<Button> {
    if page == Page::VesselLog {
        return vessel_log_grid(feed, capacity);
    }
    if let Page::Communications(recipient) = page {
        return communications(feed, recipient, capacity);
    }
    let own = feed.own_selection();
    if own.is_empty() {
        return Vec::new();
    }
    let caps = commands::shared(feed);
    let builder = build_enabled(feed, &caps).then(|| builder(feed)).flatten();
    if let Page::Modules(page) = page {
        return module_yard::buttons(feed, page, capacity, stock);
    }
    if page == Page::Formations && caps.move_order {
        return formations_page(feed, capacity);
    }
    if page == Page::Build
        && let Some(b) = builder
    {
        return build_page(feed, b, capacity);
    }
    let mut out = Vec::new();
    let mut evolve_extra = false;
    if let Some(builder) = builder {
        let (opener, second) = menu_opener(feed, builder, stock);
        out.extend(opener);
        evolve_extra = second;
    }
    if caps.rally {
        out.push(button(
            1,
            &tr("Rally"),
            Act::Target(TargetMode::Rally),
            &tooltip_key("Set rally point"),
        ));
    }
    if caps.move_order {
        out.push(button(2, &tr("Move"), Act::Target(TargetMode::Move), &tooltip_key("Move")));
        if !feed.content.as_deref().is_some_and(|db| db.profile() == sta_content::Profile::Sta1Classic) {
            out.push(button(7, &tr("Formations"), Act::OpenFormations, &tooltip_key("Choose formation")));
        }
    }
    if caps.stop {
        out.push(button(6, &tr("Stop"), Act::Stop, &tooltip_key("Stop")));
    }
    if caps.attack {
        out.push(button(
            3,
            &tr("Attack"),
            Act::Target(TargetMode::Attack),
            &tooltip_key("Attack"),
        ));
    }
    if caps.mine {
        out.push(button(4, &tr("Mine"), Act::Target(TargetMode::Mine), &tooltip_key("Mine")));
    }
    if caps.colonize {
        out.push(button(8, &tr("Colonize"), Act::Target(TargetMode::Colonize), &tooltip_key("Colonize")));
    }
    if caps.transport {
        let mut b = button(14, &tr("Transport"), Act::Target(TargetMode::Transport), &tooltip_key("Transport"));
        // Use the same aiming and stop rules as the stock control.
        if !super::super::commands::transport_can_aim(feed, &caps) && super::super::commands::rail_transport(feed).stop.is_empty() {
            b.look = Look::Locked;
        }
        out.push(b);
    }
    if caps.repair {
        // Cell 1 is the producers' Rally; a craft that can move is never one.
        out.push(button(1, &tr("Repair"), Act::Target(TargetMode::Repair), &tooltip_key("Repair at a shipyard")));
    }
    if caps.decommission {
        out.push(button(13, &tr("Decommission"), Act::Target(TargetMode::Decommission), &tooltip_key("Decommission")));
    }
    if caps.recrew {
        let mut b = button(9, &tr("Recrew"), Act::Recrew, &tooltip_key("Recrew"));
        if !caps.recrew_ready { b.look = Look::Locked; }
        out.push(b);
    }
    for (i, special) in commands::palette_specials(feed).iter().enumerate() {
        let cell = if let Some(cell) = [5, 10, 11, 12, 13, 14].get(i) {
            *cell
        } else if capacity == usize::MAX {
            9 + i
        } else {
            continue;
        };
        out.extend(special_button(feed, special, cell, own.len()));
    }
    if evolve_extra {
        let cell = (0..).find(|c| !out.iter().any(|b| b.cell == *c)).unwrap_or(0);
        out.push(evolve_button(cell));
    }
    out.sort_by_key(|b| b.cell);
    out
}

/// The formations page: the formations the content defines, else the three built-in ones.
fn formations_page(feed: &HudFeed, capacity: usize) -> Vec<Button> {
    if feed.content.as_deref().is_some_and(|db| db.profile() == sta_content::Profile::Sta1Classic) {
        return vec![button(BACK_CELL, &tr("Back"), Act::Back, &tooltip_key("Back"))];
    }
    if let Some(db) = feed.content.as_deref().filter(|db| !db.formations().is_empty()) {
        let mut out = Vec::new();
        for (slot, (f, kind)) in db
            .formations()
            .iter()
            .filter_map(|f| f.id.and_then(sta_sim::group::content_formation_kind).map(|k| (f, k)))
            .enumerate()
        {
            let Some(cell) = (0..capacity).filter(|c| *c != BACK_CELL).nth(slot) else { continue };
            out.push(button(cell, &f.name, Act::Formation(kind), &tooltip_key("Choose formation")));
        }
        out.push(button(BACK_CELL, &tr("Back"), Act::Back, &tooltip_key("Back")));
        out.sort_by_key(|b| b.cell);
        return out;
    }
    vec![
        button(0, &tr("Line"), Act::Formation(FORM_LINE), &tooltip_key("Formation: line")),
        button(1, &tr("Column"), Act::Formation(FORM_COLUMN), &tooltip_key("Formation: column")),
        button(2, &tr("Wedge"), Act::Formation(FORM_WEDGE), &tooltip_key("Formation: wedge")),
        button(BACK_CELL, &tr("Back"), Act::Back, &tooltip_key("Back")),
    ]
}

/// The build page of `b`: its items in the cells but cancel and back.
fn build_page(feed: &HudFeed, b: &UnitView, capacity: usize) -> Vec<Button> {
    let mut out = Vec::new();
    // The capacity may be `usize::MAX` (the stock palettes), so the cells are walked, never collected.
    for (slot, mut btn) in build_item_buttons(feed, b) {
        let Some(cell) = (0..capacity).filter(|c| *c != CANCEL_CELL && *c != BACK_CELL).nth(slot) else { continue };
        btn.cell = cell;
        out.push(btn);
    }
    let one = super::super::cancel::one_at_a_time(feed);
    let tip = if one { "Cancel construction" } else { "Cancel the queue" };
    let mut cancel = button(CANCEL_CELL, &tr("Cancel"), Act::Cancel(b.id), &tooltip_key(tip));
    if one && super::super::cancel::orders(feed).is_empty() {
        cancel.look = Look::Locked;
    }
    out.push(cancel);
    out.push(button(BACK_CELL, &tr("Back"), Act::Back, &tooltip_key("Back")));
    out.sort_by_key(|b| b.cell);
    out
}

/// The menu button that opens `builder`'s item page, and whether the page gets an Evolve button of its own besides.
fn menu_opener(feed: &HudFeed, builder: &UnitView, stock: bool) -> (Option<Button>, bool) {
    // A class with the research key gets the Research menu button, while its
    // contents still use the build page.
    let key = |k: &str| feed.def(builder).is_some_and(|def| def.raw.bool(k) == Some(true));
    let embryo = feed.def(builder).is_some_and(UnitDef::is_evolver);
    let research = !embryo && key("research");
    // The evolve key gives an Evolve button by the same mechanism (own sprite name and
    // tooltip keys; it opens the same item page). Read from data: the keys; that they choose
    // the button is read from the executable, static; no frame of the original yet.
    // An evolve-only class has it in the opener's place; a class with a builder key keeps
    // Build and gets Evolve in the first free cell (`grid_with`). INTERIM: the position of a second
    // menu button is STA64's choice, not determined for the original.
    // The STATE of each top-level menu button is its own (read from the executable, static; the cases with a
    // single flag measured): Research is on by its class flag alone, Build needs exactly one unit selected,
    // Evolve needs every selected unit to be of one class. No state makes another exclusive.
    let selected = feed.selected_units();
    let single = selected.len() == 1;
    let one_class = selected.iter().all(|u| u.def == selected[0].def);
    let builds = !embryo && (key("builder_ship") || key("builder_facility"));
    let research_on = research;
    let evolve_on = (embryo || key("evolve")) && one_class;
    let build_on = !embryo && single && (builds || !key("evolve"));
    // The SLOTS stay as they were (INTERIM, ambiguous in the read): after the states are set the original packs
    // the buttons that are on into the grid by their configured locations, and whether two buttons that are on
    // each get a cell of their own or share one is not settled (reading one: separate cells, the second shifts
    // the rest; reading two: a cell holds several modes and one wins). Today's slots: Research takes the opener's
    // cell and hides an Evolve that is on with it; Evolve takes the opener's cell when Build is off, else the
    // first free cell. Needs the install's button location keys and one frame of the original.
    let evolve_extra = evolve_on && build_on && !research_on && !stock;
    // The stock palette (`stock`) follows the frames of the original instead (measured, frame, modded bench, one
    // launch, stock Armada II data; the mod family's stock HUD follows it too, INTERIM, not measured for it):
    // one menu button by the flags, Evolve over Research over Build, and Build greyed with several builders.
    // INTERIM, two readings, for the other HUDs: a menu button whose own state is off (several builders selected, or an Evolve over
    // several classes) is NOT DRAWN here (reading one: the original hides it). Reading two: the original draws it
    // greyed and unusable. The read gives the state rule only (grade: read from the executable, static); whether
    // an off button is hidden or greyed is not settled and needs a frame of the original.
    let (caption, greyed) = if stock {
        // Measured (frame, modded bench, one launch): one menu button in the Build slot by each pair of class flags,
        // Evolve before Research before Build; Build drawn greyed with two builders of one class selected.
        // INFERRED, not seen: a class with all three flags shows Evolve (transitive from the pairs), and Build is
        // greyed for any selection of several builders (a mixed selection was not staged).
        // Not measured, so as on main: an Evolve over several classes is not drawn.
        let build_like = !embryo && (builds || !key("evolve"));
        if embryo || key("evolve") {
            (evolve_on.then_some("Evolve"), false)
        } else if research {
            (Some("Research"), false)
        } else if build_like {
            (Some("Build"), !single)
        } else {
            (None, false)
        }
    } else if research_on {
        (Some("Research"), false)
    } else if evolve_on && !build_on {
        (Some("Evolve"), false)
    } else if build_on {
        (Some("Build"), false)
    } else {
        (None, false)
    };
    let opener = caption.map(|caption| {
        let mut opener = button(0, &tr(caption), Act::OpenBuild, &tooltip_key(match caption { "Research" => "Research menu", "Evolve" => "Evolve menu", _ => "Build" }));
        if caption == "Research" {
            opener.sprite_names = vec!["b_research".into()];
            opener.verbose = Some(tooltip_key("Open the research menu."));
        } else if caption == "Evolve" {
            opener = evolve_button(0);
        }
        if greyed {
            opener.look = Look::Locked;
        }
        opener
    });
    (opener, evolve_extra)
}

/// The button of `special` in `cell`, `selected` being the number of own units selected; `None` when it has none.
fn special_button(feed: &HudFeed, special: &commands::PaletteSpecial, cell: usize, selected: usize) -> Option<Button> {
    let (slot, kind, members) = (&special.key, &special.kind, &special.members);
    let weapon = special_weapon(feed, special);
    if selected > 1 && weapon.is_some_and(|weapon| weapon.fleet_policy.single_selection) {
        return None;
    }
    // `showOnlyIfHasTech` (3.x): hidden, not greyed, while the team lacks the weapon's technology.
    if let (Some(weapon), Some(db)) = (weapon, feed.content.as_deref())
        && weapon.fleet_policy.hide_without_tech
        && !members.iter().any(|&(id, _)| sta_sim::specials::a1_weapon_researched(&feed.view, db, id, weapon))
    {
        return None;
    }
    let channel_on = matches!(kind, sta_sim::specials::SpecialKind::A2(_))
        && members.iter().any(|&(id, slot)| sta_sim::specials::a1_special_active(&feed.view, id, slot));
    let targeted = (*kind == sta_sim::specials::SpecialKind::Replace
        && special_targeted(feed, members) == Some(true))
        || !channel_on && matches!(
            kind,
            sta_sim::specials::SpecialKind::A2(sta_content::A2Target::Entity | sta_content::A2Target::Point)
            | sta_sim::specials::SpecialKind::A1(sta_content::A1SpecialKind::Gemini | sta_content::A1SpecialKind::EngineeringTeam | sta_content::A1SpecialKind::Stasis)
        );
    if *kind == sta_sim::specials::SpecialKind::Replace && special_targeted(feed, members).is_none() { return None; }
    // Native: a replace weapon whose `buttonSlot` key says 0 has no button. (In the Armada II family no
    // special with a slot of zero or below has one; `commands::special_list`.)
    if *kind == sta_sim::specials::SpecialKind::Replace && weapon.is_some_and(|w| w.raw.i64("buttonSlot") == Some(0)) { return None; }
    let act = if targeted { Act::Target(TargetMode::Special(*slot)) } else { Act::Special(*slot) };
    let mut b = if *kind == sta_sim::specials::SpecialKind::PointDefence {
        let (state, ready) = point_defence_state(feed, members)?;
        let status = match state {
            PointDefenceState::Off => tr("Off"),
            PointDefenceState::On => tr("On"),
            PointDefenceState::Mixed => tr("Mixed"),
        };
        let label = trf("PD: {0}", &[&status]);
        let tip = trf("Point defence: {0}", &[&status]);
        let mut b = button(cell, &label, act, &tip);
        if !ready { b.look = Look::Locked; }
        b
    } else if *kind == sta_sim::specials::SpecialKind::Cloak {
        let name = weapon.filter(|w| w.class.0 == "phasecloakdevice")
            .map_or("Cloak", |w| w.raw.str("wpnName").unwrap_or("Phase Cloak"));
        button(cell, &tr(name), act, &tooltip_key("Toggle cloak"))
    } else {
        let label = weapon.map_or("Replace", |w| w.raw.str("wpnName").unwrap_or(&w.odf));
        let mut b = button(cell, &tr(label), act, &tooltip_key(label));
        if matches!(kind, sta_sim::specials::SpecialKind::A1(_) | sta_sim::specials::SpecialKind::A2(_)) {
            // Armada II family: enabled while any selected craft may use the weapon, ready or not (read from the
            // executables, static); Fleet Operations 4 and Roots fill a recharging one (`recharge_fill`).
            b.look = if feed.content.as_deref().is_some_and(|db| members.iter().any(|&(id, slot)| match kind {
                sta_sim::specials::SpecialKind::A1(_) => sta_sim::specials::a1_special_ready(&feed.view, db, id, slot),
                sta_sim::specials::SpecialKind::A2(_) if db.profile().is_armada2() => sta_sim::specials::a2_special_takes_order(&feed.view, db, id, slot),
                sta_sim::specials::SpecialKind::A2(_) => sta_sim::specials::a2_special_ready(&feed.view, db, id, slot),
                _ => false,
            })) || super::super::recharge_fill::special_fill(feed, *slot).is_some()
                && feed.content.as_deref().is_some_and(|db| members.iter().any(|&(id, slot)| match kind {
                    // Research still greys the button out in the original (its giver test checks it).
                    sta_sim::specials::SpecialKind::A1(_) => sta_sim::specials::a1_special_researched(&feed.view, db, id, slot),
                    _ => false,
                })) { Look::Ready } else { Look::Locked };
        }
        b
    };
    if let Some(weapon) = weapon {
        if matches!(kind, sta_sim::specials::SpecialKind::Replace | sta_sim::specials::SpecialKind::Resource | sta_sim::specials::SpecialKind::A1(_) | sta_sim::specials::SpecialKind::A2(_))
            || weapon.class.0 == "phasecloakdevice"
        {
            let stem = weapon.odf.rsplit(['/', '\\']).next().unwrap_or(&weapon.odf).trim_end_matches(".odf");
            b.sprite_names = vec![format!("b_{stem}"), stem.to_owned()];
        }
        if let Some(tip) = weapon.raw.str("tooltip") {
            b.tip = tip.to_owned();
        }
        // The weapon class reads `verboseTooltip` only (read from the executable, static).
        b.verbose = weapon.raw.str("verboseTooltip").map(str::to_owned);
    }
    Some(b)
}

/// The Evolve menu button: it opens the same item page as Build (`Act::OpenBuild`).
fn evolve_button(cell: usize) -> Button {
    let mut b = button(cell, &tr("Evolve"), Act::OpenBuild, &tooltip_key("Evolve menu"));
    b.sprite_names = vec!["b_evolve".into()];
    b.verbose = Some(tooltip_key("Open the evolve menu."));
    b
}

/// The weapon a special button stands for: in the Armada II family the weapon whose entry it is (the first merged
/// unit's; the palette keeps that one's mode); elsewhere the slot's weapon when every selected owner uses the same one.
pub(in crate::ui::hud) fn selected_special_weapon(feed: &HudFeed, key: u8) -> Option<&sta_content::WeaponDef> {
    special_weapon(feed, &commands::palette_specials(feed).into_iter().find(|s| s.key == key)?)
}

/// [`selected_special_weapon`] for a palette special already at hand.
pub(in crate::ui::hud) fn special_weapon<'a>(feed: &'a HudFeed, special: &commands::PaletteSpecial) -> Option<&'a sta_content::WeaponDef> {
    let db = feed.content.as_deref()?;
    let mut weapons = special.members.iter().map(|&(id, slot)| {
        let u = feed.view.unit(id)?;
        let (_, weapon) = sta_sim::specials::specials_in_view(db, feed.def(u)?, &feed.view, id).nth(usize::from(slot))?;
        Some(weapon)
    });
    if db.profile().is_armada2() {
        return db.weapon(special.weapon);
    }
    let weapon = weapons.next()??;
    weapons.all(|other| other.is_some_and(|w| w.key == weapon.key)).then_some(weapon)
}

/// The replace weapons of a special button's units (`members`) must agree on whether they require a map pick.
pub(in crate::ui::hud) fn special_targeted(feed: &HudFeed, members: &[(EntityId, u8)]) -> Option<bool> {
    let db = feed.content.as_deref()?;
    let need_target = |&(id, slot): &(EntityId, u8)| {
        let def = feed.def(feed.view.unit(id)?)?;
        sta_sim::specials::specials_in_view(db, def, &feed.view, id).nth(usize::from(slot))
            .filter(|(kind, _)| *kind == sta_sim::specials::SpecialKind::Replace)
            .map(|(_, weapon)| weapon.base.need_target == Some(true))
    };
    let targeted = need_target(members.first()?)?;
    members.iter().all(|m| need_target(m) == Some(targeted)).then_some(targeted)
}
