//! The Fleet Operations effect bar: a row of up to ten icons over the single selection's systems picture for the
//! effects running on the selected object and the weapons its class flags to show (the three Fleet Operations hooks;
//! stock Armada II, Armada I and Native draw none). Rules read from the hooks, static, unless noted.

use bevy::prelude::*;
use bevy::ui::RelativeCursorPosition;
use sta_content::{ContentDb, EffectIconDef, Profile};
use sta_core::TICK_HZ;
use sta_sim::{ContentKey, EffectBarKind, EffectBarRow, EntityId, UnitView};

use super::super::{HudFeed, layout::R};
use super::{StockState, node};
use crate::ui::notices::Tooltip;
use crate::render::gui_sprites::GuiImage;

/// The bar holds ten icons; the rest are dropped without a sign.
const SLOTS: usize = 10;
/// An effect with less than this many seconds left blinks.
const BLINK_BELOW_TICKS: u64 = 5 * TICK_HZ as u64;
/// The sim ticks the icon spends in each blink phase: the engine's shared flash interval of 0.4 s, counted on game
/// rounds (the hook steps the icons by a tenth of a second per round; read from the hook and the executable, static),
/// so the blink follows the game speed.
const BLINK_HALF_TICKS: u64 = TICK_HZ as u64 * 2 / 5;
/// Pixels, at scale one, between icons and between the row and the picture's bottom edge.
const GAP: f32 = 2.0;
// Fixed sprite names of the line-of-sight and slow icons, the prefix of a weapon's icon and its fallback (the hooks'
// lookup names; sprite table, read from the hooks, static).
const LINE_OF_SIGHT_SPRITE: &str = "romspy_icon_si";
const SLOW_SPRITE: &str = "gravmine_icon_si";
const WEAPON_SPRITE_PREFIX: &str = "i_";
const WEAPON_SPRITE_FALLBACK: &str = "systemicon_default";
// The string keys of the line-of-sight and slow icons' tooltips (read from the hooks, static).
const LINE_OF_SIGHT_TIP: &str = "GUI_WI_SPY";
const SLOW_TIP: &str = "GUI_WI_GRAVMINE";
/// The sheet key whose colour tints a positive icon under Roots (read from the hook and the executable, static).
const ROOTS_POSITIVE_KEY: &str = "weaponIconColor";

#[derive(Component)]
pub(in crate::ui::hud) struct EffectBarIcon {
    slot: usize,
    backdrop: Entity,
    unit: EntityId,
    display: R,
    size: R,
    /// Screen units per canvas unit, for the gaps.
    scale: f32,
    active: bool,
}

/// What one slot of the bar draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum BarKind {
    LineOfSight,
    Slow,
    Weapon(ContentKey),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct BarIcon {
    pub kind: BarKind,
    pub positive: bool,
    pub blinks: bool,
}

/// The icons of one object, in the bar's four passes: granted weapons that help, the object's own flagged weapons that
/// help, then the harmful ones (line of sight, slow, harmful grants) and the own flagged weapons that harm, at most
/// [`SLOTS`]. `rows` are the object's effects in cast order, `own` its mounted weapons, `flags` a weapon class's keys
/// (the default for an unknown class, which shows).
pub(super) fn collect(rows: &[EffectBarRow], own: &[ContentKey], flags: impl Fn(ContentKey) -> EffectIconDef) -> Vec<BarIcon> {
    let mut out: Vec<BarIcon> = Vec::new();
    // The casting weapon's `showEffectIcon`; no class counts as shown.
    let shown = |row: &EffectBarRow| row.caster == ContentKey::NONE || !flags(row.caster).hidden;
    let blinks = |row: &EffectBarRow| row.ticks_left.is_some_and(|left| left < BLINK_BELOW_TICKS);
    let push = |out: &mut Vec<BarIcon>, icon: BarIcon| {
        if out.len() < SLOTS {
            out.push(icon);
        }
    };
    for row in rows {
        if let EffectBarKind::ExtraWeapon { granted } = row.kind && shown(row) && !flags(granted).negative {
            push(&mut out, BarIcon { kind: BarKind::Weapon(granted), positive: true, blinks: blinks(row) });
        }
    }
    for &weapon in own {
        let f = flags(weapon);
        if !f.negative && f.shown_as_effect {
            push(&mut out, BarIcon { kind: BarKind::Weapon(weapon), positive: true, blinks: false });
        }
    }
    for row in rows {
        if !shown(row) {
            continue;
        }
        match row.kind {
            // A line of sight needs a casting class (the spy and sleeper-agent classes only; the view lists no other).
            EffectBarKind::LineOfSight if row.caster != ContentKey::NONE => {
                push(&mut out, BarIcon { kind: BarKind::LineOfSight, positive: false, blinks: blinks(row) });
            }
            EffectBarKind::Slow => push(&mut out, BarIcon { kind: BarKind::Slow, positive: false, blinks: false }),
            EffectBarKind::ExtraWeapon { granted } if flags(granted).negative => {
                push(&mut out, BarIcon { kind: BarKind::Weapon(granted), positive: false, blinks: blinks(row) });
            }
            _ => {}
        }
    }
    for &weapon in own {
        let f = flags(weapon);
        if f.negative && f.shown_as_effect {
            push(&mut out, BarIcon { kind: BarKind::Weapon(weapon), positive: false, blinks: false });
        }
    }
    out
}

/// Whether the blinking icons show their normal tint at sim tick `tick`; they alternate every [`BLINK_HALF_TICKS`]. The
/// engine keeps a timer in each of the ten widgets, but ticks all ten with the same step on every game round (read
/// from the hook, static), so their phases never differ and one clock is the same behaviour. The clock is the view's
/// tick, which also runs while a script holds the world (inferred: the engine runs its rounds then). INTERIM: whether the engine still steps the icons while
/// the game is paused is not read; here they hold their phase, as the sim does not step.
pub(super) fn blink_on(tick: u64) -> bool {
    (tick / BLINK_HALF_TICKS).is_multiple_of(2)
}

/// The tint of an icon. Fleet Operations 3.x and 4: green and red, dim green and dim red in the off phase. Roots: the
/// sheet's `weaponIconColor` for a positive icon (green when the sheet has none or states black), red for a negative
/// one, and dark grey in the off phase of both.
pub(super) fn tint(profile: Profile, positive: bool, off_phase: bool, race: Option<Color>) -> Color {
    let roots = profile == Profile::Fo4;
    match (positive, off_phase) {
        (_, true) if roots => Color::srgb(0.15, 0.15, 0.15),
        (true, true) => Color::srgb(0.0, 0.4, 0.0),
        (false, true) => Color::srgb(0.4, 0.0, 0.0),
        (true, false) if roots => race.filter(|c| c.to_srgba().red + c.to_srgba().green + c.to_srgba().blue > 0.0).unwrap_or(Color::srgb(0.0, 1.0, 0.0)),
        (true, false) => Color::srgb(0.0, 1.0, 0.0),
        (false, false) => Color::srgb(1.0, 0.0, 0.0),
    }
}

/// The rectangle of icon `index` of `count`: the row is centred in the display with a gap after every icon (so
/// one pixel left of exact), two canvas units above its bottom edge. The horizontal offset rounds to even like the
/// engine's rounding.
pub(super) fn slot_rect(display: R, size: R, scale: f32, count: usize, index: usize) -> R {
    let step = size.w + GAP * scale;
    let x = (display.w * 0.5 - step * count as f32 * 0.5 + step * index as f32).round_ties_even();
    let y = (display.h - size.h - GAP * scale).round();
    R::new(display.x + x, display.y + y, size.w, size.h)
}

pub(super) fn spawn(
    commands: &mut Commands,
    root: Entity,
    (display, size): (R, R),
    scale: f32,
    backdrop: Entity,
    unit: &UnitView,
    db: &ContentDb,
) {
    if !db.profile().has_fo_hook() {
        return;
    }
    for slot in 0..SLOTS {
        commands.spawn((
            node(R::new(display.x, display.y, size.w, size.h)),
            GuiImage::new(WEAPON_SPRITE_FALLBACK),
            Tooltip::new(String::new()),
            EffectBarIcon { slot, backdrop, unit: unit.id, display, size, scale, active: false },
            RelativeCursorPosition::default(),
            Visibility::Hidden,
            ChildOf(root),
        ));
    }
}

/// An icon's tooltip: nothing at the short delay (the icons set no short text), then from the verbose delay the title
/// alone, or with a verbose text the title, the string table's separator and the verbose text joined in one box (Fleet
/// Operations hooks' tooltip helper, read from the hooks, static).
fn icon_tooltip(title: &str, verbose: Option<&str>) -> Tooltip {
    let tooltip = Tooltip::new(crate::shared::i18n::tooltip_key(title)).stock_verbose_class_details();
    match verbose {
        Some(verbose) => tooltip.verbose(crate::shared::i18n::tooltip_key(verbose)),
        None => tooltip,
    }
}

/// The tooltip of a weapon's icon, on the effect bar and on the systems picture: the class's `tooltip`, else its
/// `wpnName`, joined with its `verboseTooltip` (the three Fleet Operations hooks, read from the hooks, static). A
/// class with neither name shows its file name, so that the icon is never nameless (STA64's own rule).
/// STA64 looks both names up in the string table; the hooks take a `wpnName` as authored, which differs only where it
/// equals a table key.
pub(super) fn weapon_tooltip(weapon: &sta_content::WeaponDef) -> Tooltip {
    let authored = |key: &str| weapon.raw.quoted(key).filter(|value| !value.trim().is_empty());
    icon_tooltip(authored("tooltip").or_else(|| authored("wpnName")).unwrap_or(&weapon.odf), authored("verboseTooltip"))
}

/// The sprite names and the tooltip of an icon.
fn describe(icon: BarIcon, db: &ContentDb) -> (Vec<String>, Tooltip) {
    match icon.kind {
        BarKind::LineOfSight => (vec![LINE_OF_SIGHT_SPRITE.to_owned()], icon_tooltip(LINE_OF_SIGHT_TIP, None)),
        BarKind::Slow => (vec![SLOW_SPRITE.to_owned()], icon_tooltip(SLOW_TIP, None)),
        BarKind::Weapon(key) => {
            let Some(weapon) = db.weapon(key) else { return (vec![WEAPON_SPRITE_FALLBACK.to_owned()], Tooltip::new(String::new())) };
            let stem = super::weapon_icons::weapon_stem(&weapon.odf);
            (vec![format!("{WEAPON_SPRITE_PREFIX}{stem}"), WEAPON_SPRITE_FALLBACK.to_owned()], weapon_tooltip(weapon))
        }
    }
}

pub(in crate::ui::hud) fn update(
    feed: Res<HudFeed>,
    state: Option<Res<StockState>>,
    mut icons: Query<(&mut EffectBarIcon, &mut Node, &mut GuiImage, &mut Tooltip)>,
) {
    let Some(db) = feed.content.as_deref() else { return };
    let Some(unit) = icons.iter().next().map(|(icon, ..)| icon.unit) else { return };
    // The class it has now: a refit or a rank changes a craft's weapons by changing its class.
    let own = feed.view.unit(unit).map(|unit| super::weapon_icons::mounted_weapons(unit, db)).unwrap_or_default();
    let rows: Vec<EffectBarRow> = feed.view.effect_bar_rows.iter().filter(|row| row.unit == unit).copied().collect();
    let list = collect(&rows, &own, |key| db.weapon(key).map(|w| w.effect_icon).unwrap_or_default());
    let race = state.as_deref().and_then(|s| s.layout.as_ref()).and_then(|l| l.colour(ROOTS_POSITIVE_KEY));
    let phase_on = blink_on(feed.view.tick);
    for (mut icon, mut node, mut image, mut tooltip) in &mut icons {
        let Some(&entry) = list.get(icon.slot) else {
            if icon.active {
                icon.active = false;
            }
            continue;
        };
        icon.active = true;
        let r = slot_rect(icon.display, icon.size, icon.scale, list.len(), icon.slot);
        let next = super::node(r);
        if node.left != next.left || node.top != next.top {
            node.left = next.left;
            node.top = next.top;
        }
        let (names, tip) = describe(entry, db);
        if image.names != names {
            image.names = names;
        }
        let color = tint(db.profile(), entry.positive, entry.blinks && !phase_on, race);
        if image.color != color {
            image.color = color;
        }
        if *tooltip != tip {
            *tooltip = tip;
        }
    }
}

/// An icon is drawn when it is in use and the picture it sits on and its own sprite resolved (no sprite, no icon and
/// no hover target).
pub(in crate::ui::hud) fn update_visibility(
    pictures: Query<(), With<ImageNode>>,
    mut icons: Query<(Entity, &EffectBarIcon, &mut Visibility)>,
) {
    for (entity, icon, mut visibility) in &mut icons {
        let next = if icon.active && pictures.contains(icon.backdrop) && pictures.contains(entity) { Visibility::Inherited } else { Visibility::Hidden };
        if *visibility != next {
            *visibility = next;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn key(n: u32) -> ContentKey {
        ContentKey(n)
    }

    fn row(kind: EffectBarKind, caster: ContentKey, secs: Option<f32>) -> EffectBarRow {
        EffectBarRow { unit: EntityId(1), kind, caster, ticks_left: secs.map(|s| (s * TICK_HZ as f32).round() as u64) }
    }

    fn grant(granted: u32, caster: ContentKey, secs: f32) -> EffectBarRow {
        row(EffectBarKind::ExtraWeapon { granted: key(granted) }, caster, Some(secs))
    }

    /// Weapons 20 and 21 are harmful, 30 and 31 are flagged for the bar (30 helps, 31 harms), 40 hides its effects.
    fn flags(k: ContentKey) -> EffectIconDef {
        match k.0 {
            20 | 21 => EffectIconDef { negative: true, ..Default::default() },
            30 => EffectIconDef { shown_as_effect: true, ..Default::default() },
            31 => EffectIconDef { shown_as_effect: true, negative: true, ..Default::default() },
            40 => EffectIconDef { hidden: true, ..Default::default() },
            _ => EffectIconDef::default(),
        }
    }

    fn kinds(icons: &[BarIcon]) -> Vec<(BarKind, bool)> {
        icons.iter().map(|i| (i.kind, i.positive)).collect()
    }

    #[test]
    fn the_four_passes_put_the_positive_icons_first() {
        let rows = [
            grant(20, key(5), 30.0),
            row(EffectBarKind::Slow, key(5), None),
            grant(10, key(5), 30.0),
            row(EffectBarKind::LineOfSight, key(5), Some(30.0)),
        ];
        let icons = collect(&rows, &[key(31), key(30), key(7)], flags);
        assert_eq!(kinds(&icons), vec![
            (BarKind::Weapon(key(10)), true),
            (BarKind::Weapon(key(30)), true),
            (BarKind::Weapon(key(20)), false),
            (BarKind::Slow, false),
            (BarKind::LineOfSight, false),
            (BarKind::Weapon(key(31)), false),
        ]);
    }

    #[test]
    fn a_hiding_caster_hides_its_effects_and_no_caster_shows() {
        let rows = [grant(10, key(40), 30.0), row(EffectBarKind::Slow, key(40), None), grant(11, ContentKey::NONE, 30.0), row(EffectBarKind::Slow, ContentKey::NONE, None)];
        assert_eq!(kinds(&collect(&rows, &[], flags)), vec![(BarKind::Weapon(key(11)), true), (BarKind::Slow, false)]);
        // A line of sight with no casting class is not drawn.
        assert!(collect(&[row(EffectBarKind::LineOfSight, ContentKey::NONE, Some(9.0))], &[], flags).is_empty());
    }

    #[test]
    fn the_bar_keeps_the_first_ten_in_pass_order() {
        let mut rows: Vec<EffectBarRow> = (0..8).map(|_| row(EffectBarKind::Slow, key(5), None)).collect();
        rows.extend((0..4).map(|n| grant(100 + n, key(5), 30.0)));
        let icons = collect(&rows, &[key(30)], flags);
        assert_eq!(icons.len(), SLOTS);
        // Four grants, the own weapon, then five of the eight slows; the rest is dropped.
        assert!(icons[..5].iter().all(|i| i.positive));
        assert_eq!(icons.iter().filter(|i| i.kind == BarKind::Slow).count(), 5);
    }

    #[test]
    fn only_timed_effects_blink_in_their_last_five_seconds() {
        let rows = [grant(10, key(5), 4.9), grant(11, key(5), 5.0), row(EffectBarKind::Slow, key(5), None), row(EffectBarKind::LineOfSight, key(5), Some(1.0)), grant(20, key(5), 2.0)];
        let blinks: Vec<bool> = collect(&rows, &[key(30), key(31)], flags).iter().map(|i| i.blinks).collect();
        // Grants 10 and 11, own 30, then slow, line of sight, harmful grant, own 31.
        assert_eq!(blinks, vec![true, false, false, false, true, true, false]);
    }

    /// The phase follows game time: it changes every half period of the flash interval, counted in sim ticks, so at
    /// double game speed (twice the ticks per real second) twice as often in real time, and not at all while no tick
    /// passes.
    #[test]
    fn the_blink_alternates_every_half_period_of_game_time() {
        let half = BLINK_HALF_TICKS;
        assert!(blink_on(0) && blink_on(half - 1));
        assert!(!blink_on(half) && !blink_on(2 * half - 1));
        assert!(blink_on(2 * half));
    }

    /// The blink reads the sim's tick, not the app's clock: real time passing with the tick held keeps the phase.
    #[test]
    fn the_blink_holds_while_the_tick_does_not_advance() {
        use bevy::ecs::system::RunSystemOnce;
        let (mut world, db) = blink_world();
        let colour = |world: &mut World| {
            world.run_system_once(update).unwrap();
            world.query::<(&EffectBarIcon, &GuiImage)>().iter(world).find(|(icon, _)| icon.active).map(|(_, image)| image.color)
        };
        let on = colour(&mut world);
        world.resource_mut::<Time>().advance_by(std::time::Duration::from_secs_f32(0.5));
        assert_eq!(colour(&mut world), on, "real time alone changes nothing");
        let mut view = (*world.resource::<HudFeed>().view).clone();
        view.tick = BLINK_HALF_TICKS;
        world.resource_mut::<HudFeed>().view = Arc::new(view);
        let off = colour(&mut world);
        assert_ne!(off, on, "the next phase after one half period of game time");
        assert_eq!(off, Some(tint(db.profile(), true, true, None)));
    }

    /// A world with the bar of one craft carrying a helpful grant in its last seconds, at tick zero.
    fn blink_world() -> (World, Arc<ContentDb>) {
        use sta_sim::WorldSource;
        let fake = sta_content::fake::db();
        let mut builder = ContentDb::builder().profile(Profile::Fo3).features(fake.features().clone());
        for weapon in fake.weapons() {
            builder = builder.weapon(weapon.clone());
        }
        for unit in fake.units() {
            builder = builder.unit(unit.clone());
        }
        let db = Arc::new(builder.build().unwrap());
        let mut source = sta_sim::fake::ScriptedSource::from_json5(
            "{ units: [{ id: 1, def: 'fx_cruiser', owner: 1, hull: 100, rails: [{ at: 0, pos: { x: 0, y: 0, z: 0 } }] }] }",
            &db,
        )
        .unwrap();
        let mut view = (*source.step(&[]).view).clone();
        view.tick = 0;
        let granted = db.weapons().find(|w| !w.effect_icon.negative && !w.effect_icon.hidden).unwrap().key;
        view.effect_bar_rows = vec![EffectBarRow { unit: EntityId(1), kind: EffectBarKind::ExtraWeapon { granted }, caster: ContentKey::NONE, ticks_left: Some(TICK_HZ as u64) }];
        let unit = view.units[0].clone();
        let mut world = World::new();
        world.insert_resource(HudFeed { view: Arc::new(view), player: sta_sim::PlayerId(1), selected: vec![EntityId(1)], content: Some(Arc::clone(&db)), ..Default::default() });
        world.insert_resource(Time::<()>::default());
        let root = world.spawn_empty().id();
        let backdrop = world.spawn_empty().id();
        spawn(&mut world.commands(), root, (R::new(0.0, 0.0, 200.0, 100.0), R::new(0.0, 0.0, 34.0, 34.0)), 1.0, backdrop, &unit, &db);
        world.flush();
        (world, db)
    }

    #[test]
    fn an_icon_tooltip_shows_nothing_short_then_title_separator_and_verbose_text() {
        use crate::ui::notices::TipDelays;
        let look = |key: &str| match key {
            "TITLE" => "Title".to_owned(),
            "LONG" => "Long text".to_owned(),
            "GUI_CP_TOOLTIP_SEPARATE" => "!".to_owned(),
            other => other.to_owned(),
        };
        let delays = TipDelays { short: 0.5, verbose: 3.0 };
        let joined = icon_tooltip("TITLE", Some("LONG"));
        assert_eq!(joined.stock_text_at(0.6, &delays, &look), None, "no short tooltip");
        assert_eq!(joined.stock_text_at(3.1, &delays, &look).as_deref(), Some("Title!\nLong text"));
        let plain = icon_tooltip("TITLE", None);
        assert_eq!(plain.stock_text_at(0.6, &delays, &look), None, "no short tooltip");
        assert_eq!(plain.stock_text_at(3.1, &delays, &look).as_deref(), Some("Title"));
    }

    #[test]
    fn a_weapon_without_a_tooltip_is_named_by_its_wpn_name() {
        let named = |odf: &str| {
            let fake = sta_content::fake::db();
            let mut weapon = fake.weapons().find(|w| w.odf == "fx_beam").unwrap().clone();
            weapon.raw = Arc::new(sta_odf::resolve("fx_beam", &mut |_| Some(odf.to_owned())).unwrap());
            let tip = weapon_tooltip(&weapon);
            (tip.short, tip.verbose)
        };
        let bare = |key: &str| crate::shared::i18n::tooltip_key(key).to_string();
        assert_eq!(named("tooltip = \"Lance\"\nwpnName = \"Beam\"\nverboseTooltip = \"Long\"\n"), (bare("Lance"), Some(bare("Long"))));
        assert_eq!(named("wpnName = \"Beam\"\nverboseTooltip = \"Long\"\n"), (bare("Beam"), Some(bare("Long"))));
        assert_eq!(named("tooltip = \"\"\nwpnName = \"Beam\"\n"), (bare("Beam"), None));
        assert_eq!(named("classLabel = \"cannon\"\n"), (bare("fx_beam"), None));
    }

    #[test]
    fn tints_follow_the_hook_and_roots_replaces_them() {
        let green = Color::srgb(0.0, 1.0, 0.0);
        let red = Color::srgb(1.0, 0.0, 0.0);
        for profile in [Profile::Fo3, Profile::FleetOps4] {
            let race = Some(Color::srgb(0.6, 0.6, 0.95));
            assert_eq!(tint(profile, true, false, race), green);
            assert_eq!(tint(profile, false, false, race), red);
            assert_eq!(tint(profile, true, true, race), Color::srgb(0.0, 0.4, 0.0));
            assert_eq!(tint(profile, false, true, race), Color::srgb(0.4, 0.0, 0.0));
        }
        let race = Color::srgb(0.6, 0.6, 0.95);
        assert_eq!(tint(Profile::Fo4, true, false, Some(race)), race);
        assert_eq!(tint(Profile::Fo4, true, false, None), green);
        assert_eq!(tint(Profile::Fo4, true, false, Some(Color::srgb(0.0, 0.0, 0.0))), green);
        assert_eq!(tint(Profile::Fo4, false, false, Some(race)), red);
        let grey = Color::srgb(0.15, 0.15, 0.15);
        assert_eq!((tint(Profile::Fo4, true, true, Some(race)), tint(Profile::Fo4, false, true, None)), (grey, grey));
    }

    #[test]
    fn the_row_is_centred_with_a_gap_after_every_icon() {
        let display = R::new(100.0, 50.0, 512.0, 128.0);
        let size = R::new(0.0, 0.0, 34.0, 34.0);
        // One icon: 256 - 18 = 238; two: 256 - 36 and 256 - 36 + 36; ten: 256 - 180.
        assert_eq!(slot_rect(display, size, 1.0, 1, 0), R::new(338.0, 142.0, 34.0, 34.0));
        assert_eq!(slot_rect(display, size, 1.0, 2, 0).x, 320.0);
        assert_eq!(slot_rect(display, size, 1.0, 2, 1).x, 356.0);
        assert_eq!(slot_rect(display, size, 1.0, 10, 0).x, 176.0);
        assert_eq!(slot_rect(display, size, 1.0, 10, 9).x, 500.0);
        // An odd width rounds the half to even.
        assert_eq!(slot_rect(R::new(0.0, 0.0, 513.0, 128.0), size, 1.0, 2, 0).x, 220.0);
    }

    #[test]
    fn the_bar_spawns_for_the_hook_profiles_only_and_draws_a_grant() {
        use sta_sim::WorldSource;
        for profile in Profile::ALL {
            let fake = sta_content::fake::db();
            let mut builder = ContentDb::builder().profile(profile).features(fake.features().clone());
            for weapon in fake.weapons() {
                builder = builder.weapon(weapon.clone());
            }
            for unit in fake.units() {
                builder = builder.unit(unit.clone());
            }
            let db = builder.build().unwrap();
            let mut source = sta_sim::fake::ScriptedSource::from_json5(
                "{ units: [{ id: 1, def: 'fx_cruiser', owner: 1, hull: 100, rails: [{ at: 0, pos: { x: 0, y: 0, z: 0 } }] }] }",
                &db,
            )
            .unwrap();
            let view = source.step(&[]).view;
            let mut world = World::new();
            let root = world.spawn_empty().id();
            let backdrop = world.spawn_empty().id();
            spawn(&mut world.commands(), root, (R::new(0.0, 0.0, 200.0, 100.0), R::new(0.0, 0.0, 34.0, 34.0)), 1.0, backdrop, &view.units[0], &db);
            world.flush();
            let count = world.query::<&EffectBarIcon>().iter(&world).count();
            assert_eq!(count, if profile.has_fo_hook() { SLOTS } else { 0 }, "{profile:?}");
        }
    }

    /// A craft that changes its class shows the flagged weapons of the class it has now.
    #[test]
    fn the_bar_follows_the_crafts_present_class() {
        use bevy::ecs::system::RunSystemOnce;
        use sta_sim::WorldSource;
        for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            let fake = sta_content::fake::db();
            let mut builder = ContentDb::builder().profile(profile).features(fake.features().clone());
            for weapon in fake.weapons() {
                let mut weapon = weapon.clone();
                weapon.effect_icon.shown_as_effect = true;
                builder = builder.weapon(weapon);
            }
            for unit in fake.units() {
                let mut unit = unit.clone();
                let mounted = if unit.odf == "fx_frigate" { "weapon1 = fx_torpedo\n" } else { "weapon1 = fx_beam\n" };
                unit.raw = Arc::new(sta_odf::resolve(&unit.odf, &mut |_| Some(mounted.to_owned())).unwrap());
                builder = builder.unit(unit);
            }
            let db = Arc::new(builder.build().unwrap());
            let mut source = sta_sim::fake::ScriptedSource::from_json5(
                "{ units: [{ id: 1, def: 'fx_cruiser', owner: 1, hull: 100, rails: [{ at: 0, pos: { x: 0, y: 0, z: 0 } }] }] }",
                &db,
            )
            .unwrap();
            let mut view = (*source.step(&[]).view).clone();
            let unit = view.units[0].clone();
            let mut world = World::new();
            world.insert_resource(HudFeed {
                view: Arc::new(view.clone()), player: sta_sim::PlayerId(1), selected: vec![EntityId(1)], content: Some(Arc::clone(&db)), ..Default::default()
            });
            let root = world.spawn_empty().id();
            let backdrop = world.spawn_empty().id();
            spawn(&mut world.commands(), root, (R::new(0.0, 0.0, 200.0, 100.0), R::new(0.0, 0.0, 34.0, 34.0)), 1.0, backdrop, &unit, &db);
            world.flush();
            let shown = |world: &mut World| -> Vec<String> {
                world.run_system_once(update).unwrap();
                world.query::<(&EffectBarIcon, &GuiImage)>().iter(world).filter(|(icon, _)| icon.active).map(|(_, image)| image.names[0].clone()).collect()
            };
            assert_eq!(shown(&mut world), ["i_fx_beam"], "{profile:?}");
            view.units[0].def = db.key("fx_frigate").unwrap();
            world.resource_mut::<HudFeed>().view = Arc::new(view);
            assert_eq!(shown(&mut world), ["i_fx_torpedo"], "{profile:?}: the new class");
        }
    }

    /// Roots: a positive icon takes the `weaponIconColor` of the sheet the local player's interface was loaded from,
    /// fixed for the match; the selected object's race and owner play no part (read from the Roots hook and engine,
    /// static). Here the selection is an enemy craft of another race. Invented sheet colour.
    #[test]
    fn roots_positive_tint_is_the_local_sheets_whatever_the_selection() {
        use bevy::ecs::system::RunSystemOnce;
        use sta_sim::WorldSource;
        let fake = sta_content::fake::db();
        let mut builder = ContentDb::builder().profile(Profile::Fo4).features(fake.features().clone());
        for weapon in fake.weapons() {
            builder = builder.weapon(weapon.clone());
        }
        for unit in fake.units() {
            let mut unit = unit.clone();
            unit.race = "otherrace".into();
            builder = builder.unit(unit);
        }
        let db = Arc::new(builder.build().unwrap());
        let mut source = sta_sim::fake::ScriptedSource::from_json5(
            "{ units: [{ id: 1, def: 'fx_cruiser', owner: 2, hull: 100, rails: [{ at: 0, pos: { x: 0, y: 0, z: 0 } }] }] }",
            &db,
        )
        .unwrap();
        let mut view = (*source.step(&[]).view).clone();
        let granted = db.weapons().find(|w| !w.effect_icon.negative && !w.effect_icon.hidden).unwrap().key;
        view.effect_bar_rows = vec![EffectBarRow {
            unit: EntityId(1), kind: EffectBarKind::ExtraWeapon { granted }, caster: ContentKey::NONE, ticks_left: Some(60 * TICK_HZ as u64),
        }];
        let unit = view.units[0].clone();
        let sheet = super::super::layout::StockLayout::new(
            &sta_content::GuiCfg::parse("t.cfg", "weaponIconColor=0.25 0.5 0.75\n").0.layout_auto(),
            Vec2::new(1600.0, 1200.0),
        );
        let mut world = World::new();
        world.insert_resource(HudFeed {
            view: Arc::new(view), player: sta_sim::PlayerId(1), selected: vec![EntityId(1)], content: Some(Arc::clone(&db)), ..Default::default()
        });
        world.insert_resource(Time::<()>::default());
        world.insert_resource(StockState { layout: Some(sheet), ..Default::default() });
        let root = world.spawn_empty().id();
        let backdrop = world.spawn_empty().id();
        spawn(&mut world.commands(), root, (R::new(0.0, 0.0, 200.0, 100.0), R::new(0.0, 0.0, 34.0, 34.0)), 1.0, backdrop, &unit, &db);
        world.flush();
        world.run_system_once(update).unwrap();
        let colours: Vec<Color> = world.query::<(&EffectBarIcon, &GuiImage)>().iter(&world)
            .filter(|(icon, _)| icon.active).map(|(_, image)| image.color).collect();
        assert_eq!(colours, vec![Color::srgba(0.25, 0.5, 0.75, 1.0)]);
    }
}
