//! The Armada I speed rail: authored special slots 1..5, then the separator and TRANSPORT.
//!
//! Rules and their grade (read from the executable, static, and from the install's cfg and manual):
//! - The rail has seven positions, left to right, in the sheet's `speedSingleButtonArea` rectangle
//!   moved right by the earlier positions: a button position advances by its width plus
//!   `speedSingleButtonGap`, the separator position by the separator's width
//!   (`speedSeparatorArea`) plus the gap. Positions 0 to 4 are production jobs or special weapons,
//!   position 5 is the separator (`speedSeparator` sprite), position 6 is TRANSPORT.
//! - The separator and the transport slot belong to every selected craft; a selection of several
//!   units shows one transport button (the shared capability, as for every other command).
//! - The button's art is the install's `b_transport` and its tooltip keys are
//!   `GUI_CP_TRANS_TOOLTIP` and `GUI_CP_TRANS_VTOOLTIP`; the press arms the same target pick as any
//!   other TRANSPORT press (`Act::Target(TargetMode::Transport)`), and the click issues
//!   `Order::Transport` for the ready carriers through the normal command queue.
//! - The button is lit while every selected unit transports; while the lead one does, a press
//!   sends `Order::StopTransport` for those that do (measured on the original).
//! - The stock button and its T shortcut allow aiming whenever the carrier has crew.
//!   The target pick still checks the carrier's crew floor before issuing an order.

use std::collections::BTreeMap;

use sta_content::{A2Target, A1SpecialKind, ContentDb, WeaponDef};
use sta_sim::command::{Order, Target};
use sta_sim::specials::{self, SpecialKind};
use sta_sim::view::UnitFlags;
use sta_sim::{EntityId, UnitView, Vec3};

use super::{super::layout::StockLayout, panel_origin};
use crate::ui::{
    hud::{
        commands,
        layout::R,
        model::{Act, Button, HudFeed, Look, TargetMode},
    },
    i18n::{Strings, tr},
};

/// Positions on the rail, left to right (7 buttons, 0 to 6).
const POSITIONS: usize = 7;
/// The separator's position (the slot just before transport).
const SEPARATOR: usize = 5;
/// The transport button's position.
const TRANSPORT: usize = 6;

/// `Button.cell` values at or above this are rail positions (`cell - RAIL_BASE`), not control slots.
pub(in crate::ui::hud) const RAIL_BASE: usize = 100;

/// The rectangle of rail position `at` in screen units, from the sheet's keys; `None` without the
/// rail's keys or past the last position.
pub(in crate::ui::hud) fn rect(layout: &StockLayout, at: usize) -> Option<R> {
    if at >= POSITIONS {
        return None;
    }
    let (_, origin) = panel_origin(layout, "speed")?;
    let button = layout.raw_rect("speedSingleButtonArea").filter(|r| r.w > 0 && r.h > 0)?;
    let separator = layout.raw_rect("speedSeparatorArea").filter(|r| r.w > 0 && r.h > 0)?;
    let gap = layout.number("speedSingleButtonGap").filter(|g| g.is_finite() && *g >= 0.0).map_or(0, |g| g as i32);
    let before: i32 = (0..at).map(|k| if k == SEPARATOR { separator.w } else { button.w } + gap).sum();
    layout.at_shifted(origin, if at == SEPARATOR { "speedSeparatorArea" } else { "speedSingleButtonArea" }, before)
}

/// The first five rail positions are the producer's queue in Armada I and A1Compat.
pub(in crate::ui::hud) fn queue_slots(layout: &StockLayout) -> Vec<(usize, R)> {
    (0..SEPARATOR).filter_map(|index| rect(layout, index).map(|r| (index, r))).collect()
}

#[derive(Clone, Copy)]
struct Provider<'a> {
    slot: u8,
    kind: SpecialKind,
    weapon: &'a WeaponDef,
    priority: i64,
    enabled: bool,
    active: bool,
}

impl Provider<'_> {
    fn matches(self, other: Self) -> bool {
        let launcher = match (self.weapon.raw.class_label(), other.weapon.raw.class_label()) {
            (Some(a), Some(b)) => a.eq_ignore_ascii_case(b),
            (None, None) => true,
            _ => false,
        };
        self.kind == other.kind && self.priority == other.priority
            && self.weapon.class == other.weapon.class && launcher
    }

    fn aim(self) -> Option<A2Target> {
        match self.kind {
            SpecialKind::A1(A1SpecialKind::Gemini | A1SpecialKind::EngineeringTeam) => Some(A2Target::Entity),
            SpecialKind::A1(A1SpecialKind::Stasis) => Some(A2Target::Point),
            SpecialKind::A2(target @ (A2Target::Entity | A2Target::Point)) if !self.active => Some(target),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Default)]
struct RailSlot<'a> {
    provider: Option<Provider<'a>>,
    conflict: Option<bool>,
}

fn unit_slots<'a>(feed: &'a HudFeed, db: &'a ContentDb, unit: &UnitView) -> ([RailSlot<'a>; SEPARATOR], i64) {
    let mut rail = [RailSlot::default(); SEPARATOR];
    let mut max_priority = 0;
    let Some(def) = db.unit(unit.def).filter(|_| crate::ui::hud::model::finished(unit)) else {
        return (rail, max_priority);
    };
    for (slot, (kind, weapon)) in specials::specials_in_view(db, def, &feed.view, unit.id).enumerate() {
        let Ok(slot) = u8::try_from(slot) else { break };
        let provider_kind = matches!(kind, SpecialKind::A1(_) | SpecialKind::A2(_) | SpecialKind::Cloak)
            || kind == SpecialKind::PointDefence && weapon.a1_special.is_some();
        if !provider_kind || kind == SpecialKind::A1(A1SpecialKind::DetectCloak)
            || crate::ui::hud::avatar::choice_weapon(db, def, &feed.view, unit.id, usize::from(slot))
            || db.tech_tree().is_some_and(|t| t.entry(&weapon.odf).map_or(!weapon.campaign_transwarp(), |e| e.withheld))
        {
            continue;
        }
        let Some(position) = weapon.raw.i64("buttonSlot").filter(|n| (1..=SEPARATOR as i64).contains(n)) else {
            continue;
        };
        let active = specials::a1_special_active(&feed.view, unit.id, slot)
            || kind == SpecialKind::Cloak && unit.flags.contains(UnitFlags::CLOAKED);
        let enabled = active || match kind {
            SpecialKind::Cloak => specials::a1_weapon_researched(&feed.view, db, unit.id, weapon),
            SpecialKind::A2(_) if db.profile() == sta_content::Profile::Sta1Classic => {
                specials::a2_special_researched(&feed.view, db, unit.id, slot)
            }
            _ if db.profile() == sta_content::Profile::Sta1Classic => {
                specials::a1_special_researched(&feed.view, db, unit.id, slot)
            }
            _ => special_ready(feed, db, unit.id, slot, kind),
        };
        let priority = weapon.raw.i64("buttonPriority").unwrap_or_default();
        max_priority = max_priority.max(priority);
        // Craft's provider table takes the last visible mount assigned to a position.
        rail[position as usize - 1].provider = Some(Provider { slot, kind, weapon, priority, enabled, active });
    }
    (rail, max_priority)
}

fn selection_slots(feed: &HudFeed) -> [RailSlot<'_>; SEPARATOR] {
    let Some(db) = feed.content.as_deref() else { return Default::default() };
    let mut tables = feed.selected_units().into_iter().filter(|u| u.owner == feed.player)
        .map(|u| unit_slots(feed, db, u));
    let Some((mut selected, mut max_priority)) = tables.next() else { return Default::default() };
    for (other, other_priority) in tables {
        for (row, incoming) in selected.iter_mut().zip(other) {
            if row.provider.is_some_and(|mode| mode.priority > 0 && mode.priority < other_priority) {
                *row = RailSlot::default();
            }
            let Some(incoming) = incoming.provider else { continue };
            if row.conflict == Some(true) || row.conflict == Some(false) && !incoming.enabled
                || incoming.priority > 0 && incoming.priority < max_priority
            {
                continue;
            }
            match row.provider {
                None => {
                    row.provider = Some(incoming);
                    max_priority = max_priority.max(incoming.priority);
                }
                Some(mut previous) if previous.matches(incoming) => {
                    previous.enabled |= incoming.enabled;
                    previous.active &= incoming.active;
                    row.provider = Some(previous);
                }
                Some(previous) if previous.enabled == incoming.enabled => {
                    *row = RailSlot { provider: None, conflict: Some(incoming.enabled) };
                }
                Some(_) if incoming.enabled => {
                    row.provider = Some(incoming);
                    max_priority = max_priority.max(incoming.priority);
                }
                Some(_) => {}
            }
        }
    }
    selected
}

fn selected_provider(feed: &HudFeed, position: u8) -> Option<Provider<'_>> {
    selection_slots(feed).get(usize::from(position))?.provider
}

pub(in crate::ui::hud) fn special_weapon(feed: &HudFeed, position: u8) -> Option<&WeaponDef> {
    selected_provider(feed, position).map(|p| p.weapon)
}

pub(in crate::ui::hud) fn special_active(feed: &HudFeed, position: u8) -> bool {
    selected_provider(feed, position).is_some_and(|p| p.active)
}

pub(in crate::ui::hud) fn special_can_aim(feed: &HudFeed, position: u8) -> bool {
    selected_provider(feed, position).is_some_and(|p| p.enabled && p.aim().is_some())
}

fn special_ready(feed: &HudFeed, db: &ContentDb, id: EntityId, slot: u8, kind: SpecialKind) -> bool {
    match kind {
        SpecialKind::Cloak => true,
        SpecialKind::A2(_) => specials::a2_special_ready(&feed.view, db, id, slot),
        _ => specials::a1_special_ready(&feed.view, db, id, slot),
    }
}

/// A rail button dispatches its selected provider type through each ship's own slot.
pub(in crate::ui::hud) fn special_orders(
    feed: &HudFeed, position: u8, entity: Option<EntityId>, point: Option<Vec3>,
) -> Option<(Vec<Order>, Vec<EntityId>)> {
    let db = feed.content.as_deref()?;
    let selected = selected_provider(feed, position).filter(|p| p.enabled)?;
    let members: Vec<_> = feed.selected_units().into_iter().filter(|u| u.owner == feed.player).filter_map(|u| {
        let (rows, _) = unit_slots(feed, db, u);
        let provider = rows.into_iter().filter_map(|row| row.provider).find(|p| p.matches(selected) && p.enabled)?;
        special_ready(feed, db, u.id, provider.slot, provider.kind).then_some((u.id, provider.slot))
    }).collect();
    let target = match selected.aim() {
        Some(A2Target::Entity) => Target::Entity(entity?),
        Some(A2Target::Point) if matches!(selected.kind, SpecialKind::A2(_)) && entity.is_some()
            && members.iter().all(|&(id, slot)| specials::a2_special_can_snap_to_entity(&feed.view, db, id, slot)) =>
        {
            Target::Entity(entity?)
        }
        Some(A2Target::Point) => Target::Point(point?),
        _ => Target::None,
    };
    let mut slots: BTreeMap<u8, Vec<EntityId>> = BTreeMap::new();
    let mut actors = Vec::new();
    for (actor, slot) in members {
        let legal = match selected.kind {
            SpecialKind::A1(_) if target != Target::None => specials::a1_special_target_ok(&feed.view, db, actor, slot, target),
            SpecialKind::A2(_) if target != Target::None => specials::a2_special_target_ok(&feed.view, db, actor, slot, target),
            _ => true,
        };
        if legal {
            actors.push(actor);
            slots.entry(slot).or_default().push(actor);
        }
    }
    (!actors.is_empty()).then(|| (slots.into_iter().map(|(slot, units)| Order::Special { units, slot, target }).collect(), actors))
}

/// The rail's authored special positions and transport button.
pub(in crate::ui::hud) fn buttons(feed: &HudFeed, strings: Option<&Strings>) -> Vec<Button> {
    let caps = commands::shared(feed);
    let transport_enabled = commands::transport_can_aim(feed, &caps);
    let word = |key: &str, fallback: &str| {
        strings.map(|s| s.tooltip_text(key)).filter(|t| *t != key).map_or_else(|| fallback.replace('^', ""), |t| t.replace('^', ""))
    };
    let mut out: Vec<_> = selection_slots(feed).into_iter().enumerate().filter_map(|(index, row)| {
        let mode = row.provider?;
        let weapon = mode.weapon;
        let stem = weapon.odf.rsplit(['/', '\\']).next().unwrap_or(&weapon.odf).trim_end_matches(".odf");
        let label = weapon.raw.str("wpnName").unwrap_or(stem);
        let position = index as u8;
        Some(Button {
            cell: RAIL_BASE + index,
            label: tr(label).to_uppercase(),
            act: if mode.aim().is_some() { Act::Target(TargetMode::RailSpecial(position)) } else { Act::RailSpecial(position) },
            look: if mode.enabled { Look::Ready } else { Look::Locked },
            tip: weapon.raw.str("tooltip").map_or_else(|| tr(label), |tip| word(tip, tip)),
            verbose: weapon.raw.str("verboseTooltip").map(|tip| word(tip, tip)),
            sprite_names: vec![format!("b_{stem}")],
            keep_label: false,
            requirements: Vec::new(),
        })
    }).collect();
    if !caps.transport { return out; }
    let label = tr("Transport");
    out.push(
        Button {
            cell: RAIL_BASE + TRANSPORT,
            label: label.to_uppercase(),
            act: Act::Target(TargetMode::Transport),
            // A running transport can always be stopped, also once the crew is at the floor.
            look: if transport_enabled || !commands::rail_transport(feed).stop.is_empty() { Look::Ready } else { Look::Locked },
            tip: word("GUI_CP_TRANS_TOOLTIP", &label),
            verbose: strings.map(|s| s.tooltip_text("GUI_CP_TRANS_VTOOLTIP")).filter(|t| *t != "GUI_CP_TRANS_VTOOLTIP").map(|t| t.replace('^', "")),
            sprite_names: vec!["b_transport".into()],
            keep_label: false,
            requirements: Vec::new(),
        },
    );
    out
}

/// The separator's rectangle and sprite (`speedSeparatorArea`, `speedSeparator`).
pub(in crate::ui::hud) fn separator(layout: &StockLayout) -> Option<(R, String)> {
    Some((rect(layout, SEPARATOR)?, layout.name("speedSeparator")?.to_owned()))
}
