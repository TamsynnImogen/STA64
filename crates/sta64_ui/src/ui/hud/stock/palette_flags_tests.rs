//! The Armada II family's command palette flags: the flag word's defaults, `source` and `dest` of the command
//! ODFs, the fixed menu openers and a command key over an object (read from the executable, static). Invented
//! names throughout.

use std::sync::Arc;

use bevy::ecs::system::RunSystemOnce;
use sta_content::{ContentDb, Profile, UnitDef};
use sta_sim::command::{CommandKind, Order};
use sta_sim::view::{UnitFlags, UnitView};
use sta_sim::{EntityId, Fixed, PlayerId, Vec3 as SimVec3, WorldView};

use super::*;
use crate::input::orders::Aim;
use crate::shared::selection::OrderTargets;
use crate::input::select::AimState;
use crate::render::units::SelectRadius;
use crate::sim_link::{CommandQueue, OrderIssued, SimEntity};
use crate::ui::hud::{HudPointer, HudState, ghost};
use crate::shared::notices::Notice;

const ME: PlayerId = PlayerId(1);

/// An Armada II family ODF of class `class` (it has a classLabel) with `keys`, on a copy of the fake cruiser.
fn legacy(name: &str, class: &str, keys: &str) -> UnitDef {
    let fake = sta_content::fake::db();
    let mut def = fake.units().find(|u| u.odf == "fx_cruiser").unwrap().clone();
    def.odf = name.to_owned();
    def.class = sta_content::ClassLabel(class.to_owned());
    let text = format!("classLabel = \"{class}\"\n{keys}");
    def.raw = Arc::new(sta_odf::resolve(name, &mut |_| Some(text.clone())).unwrap());
    def
}

/// Units `(id, def, owner)` of `defs` under `profile`, `selected` selected.
fn feed(profile: Profile, defs: Vec<UnitDef>, units: &[(u32, &str, PlayerId)], selected: &[u32]) -> HudFeed {
    let fake = sta_content::fake::db();
    let mut builder = ContentDb::builder().profile(profile).features(profile.features());
    for weapon in fake.weapons() {
        builder = builder.weapon(weapon.clone());
    }
    for def in defs {
        builder = builder.unit(def);
    }
    let db = Arc::new(builder.build().unwrap());
    let units = units.iter().map(|&(id, odf, owner)| UnitView {
        id: EntityId(id), def: db.key(odf).unwrap(), owner,
        pos: SimVec3::ZERO, heading: (Fixed::ZERO, Fixed::ONE), speed: Fixed::ZERO,
        hull: [Fixed::ONE; 2], shields: [[Fixed::ZERO; 2]; 4],
        crew: Some([Fixed::from_int(40), Fixed::from_int(50)]), energy: None, autonomy: None,
        flags: UnitFlags::SELECTABLE, progress: None,
    }).collect();
    HudFeed {
        view: Arc::new(WorldView { units, ..Default::default() }),
        player: ME, selected: selected.iter().copied().map(EntityId).collect(), content: Some(db), ..Default::default()
    }
}

fn record(source: &[&str], source_not: &[&str], dest: &[&str], needs_target: bool) -> NativeCommand {
    let names = |list: &[&str]| list.iter().map(|s| (*s).to_owned()).collect();
    NativeCommand { source: names(source), source_not: names(source_not), dest: names(dest), needs_target, ..Default::default() }
}

fn unit(feed: &HudFeed, id: u32) -> &UnitView {
    feed.view.unit(EntityId(id)).unwrap()
}

#[test]
fn source_lists_drop_unknown_names_and_an_object_without_flags_gets_no_command() {
    let f = feed(Profile::Sta2Classic, vec![
        legacy("pf_ship", "craft", "ship = 1\n"),
        legacy("pf_bare", "craft", "can_guard = 0\ncan_repair = 0\n"),
    ], &[(1, "pf_ship", ME), (2, "pf_bare", ME)], &[1, 2]);
    let (ship, bare) = (unit(&f, 1), unit(&f, 2));
    // A name the engine does not know neither requires nor excludes anything.
    assert!(orders::source_allowed(&f, &record(&["ship", "pf_made_up"], &[], &[], false), ship));
    assert!(orders::source_allowed(&f, &record(&["ship"], &["pf_made_up"], &[], false), ship));
    // An empty flag word: no command, unless the command names a negative flag.
    assert!(orders::source_allowed(&f, &record(&[], &[], &[], false), ship));
    assert!(!orders::source_allowed(&f, &record(&[], &[], &[], false), bare));
    assert!(orders::source_allowed(&f, &record(&[], &["planet"], &[], false), bare));
    // Any-of with an empty list passes only an object without flags.
    let any = NativeCommand { source_any: true, ..record(&[], &["planet"], &[], false) };
    assert!(orders::source_allowed(&f, &any, bare) && !orders::source_allowed(&f, &any, ship));
}

#[test]
fn the_flag_word_defaults_follow_the_engine() {
    let mut half = legacy("pf_half", "craft", "");
    half.special_energy_max = Fixed::from_f64(0.5);
    let mut whole = legacy("pf_whole", "craft", "");
    whole.special_energy_max = Fixed::ONE;
    let f = feed(Profile::Fo3, vec![
        legacy("pf_producer", "producer", ""),
        legacy("pf_yard", "shipyard", "alert = 0\n"),
        legacy("pf_craft", "craft", ""),
        half, whole,
        legacy("pf_flag_half", "craft", "show_sw_autonomy = 0.5\n"),
        legacy("pf_flag_more", "craft", "show_sw_autonomy = 1.5\n"),
    ], &[(1, "pf_producer", ME), (2, "pf_yard", ME), (3, "pf_craft", ME), (4, "pf_half", ME), (5, "pf_whole", ME),
        (6, "pf_flag_half", ME), (7, "pf_flag_more", ME)], &[]);
    let flag = |id, key| orders::has_flag(&f, unit(&f, id), key);
    assert!(flag(1, "alert"), "every producer class defaults alert to on");
    assert!(!flag(2, "alert"), "an explicit zero wins");
    assert!(!flag(3, "alert") && flag(3, "can_guard") && flag(3, "can_repair"));
    assert!(!flag(3, "transporter") && !flag(3, "ship") && !flag(3, "has_hitpoints"), "every other flag is off");
    assert!(!flag(4, "show_sw_autonomy"), "special energy is read as a whole number");
    assert!(flag(5, "show_sw_autonomy"));
    // An explicit flag is read as an integer: a fraction is cut to its whole part.
    assert!(!flag(6, "show_sw_autonomy") && flag(7, "show_sw_autonomy"));
}

/// A flag an original ODF leaves out: Native and Armada I take it from the unit's class, the Armada II family has it
/// off. The name `mobile` is known in the first two only.
#[test]
fn a_missing_flag_and_the_mobile_name_per_game() {
    for profile in Profile::ALL {
        let class_roles = match profile {
            Profile::Native | Profile::Sta1Classic => true,
            Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => false,
        };
        let f = feed(profile, vec![legacy("pf_plain", "craft", ""), legacy("pf_still", "craft", "ship = 1\nmobile = 0\n")], &[(1, "pf_plain", ME), (2, "pf_still", ME)], &[1, 2]);
        assert_eq!(orders::has_flag(&f, unit(&f, 1), "ship"), class_roles, "{profile:?}");
        assert_eq!(!orders::source_allowed(&f, &record(&["ship", "mobile"], &[], &[], false), unit(&f, 2)), class_roles, "{profile:?}");
    }
}

/// Sweep M2: `mobile` is STA64's own source name. The Armada II family drops it like any unknown name, so neither a
/// `mobile` key in the unit ODF nor the unit's movement decides the command there; Native keeps it.
#[test]
fn the_armada_two_family_drops_the_native_mobile_source_name() {
    let defs = || vec![legacy("pf_still", "craft", "ship = 1\nmobile = 0\n"), legacy("pf_keen", "craft", "ship = 1\nmobile = 1\n")];
    let units = [(1, "pf_still", ME), (2, "pf_keen", ME)];
    let needs_mobile = record(&["ship", "mobile"], &[], &[], false);
    let excludes_mobile = record(&["ship"], &["mobile"], &[], false);
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let f = feed(profile, defs(), &units, &[1, 2]);
        assert!(orders::source_allowed(&f, &needs_mobile, unit(&f, 1)), "{profile:?}");
        assert!(orders::source_allowed(&f, &excludes_mobile, unit(&f, 2)), "{profile:?}");
    }
    let f = feed(Profile::Native, defs(), &units, &[1, 2]);
    assert!(!orders::source_allowed(&f, &needs_mobile, unit(&f, 1)));
    assert!(!orders::source_allowed(&f, &excludes_mobile, unit(&f, 2)));
}

#[test]
fn dest_decides_whether_a_command_key_gives_its_order_at_once() {
    let f = feed(Profile::Fo4, vec![
        legacy("pf_ship", "craft", "ship = 1\nhas_hitpoints = 1\nhas_crew = 1\n"),
        legacy("pf_rock", "craft", "spatial_object = 1\nhas_resource = 1\n"),
    ], &[(1, "pf_ship", ME), (2, "pf_ship", PlayerId(2)), (3, "pf_rock", PlayerId(0))], &[1]);
    let (me, ship, rock) = (unit(&f, 1), unit(&f, 2), unit(&f, 3));
    let attack = record(&[], &[], &["has_hitpoints"], true);
    assert!(orders::executes_at_once(&f, &attack, me, Some(ship)));
    assert!(!orders::executes_at_once(&f, &attack, me, Some(rock)));
    assert!(!orders::executes_at_once(&f, &attack, me, None), "empty space is a spatial object");
    assert!(!orders::executes_at_once(&f, &attack, me, Some(me)), "the unit itself takes no targeted command");
    let harvest = record(&[], &[], &["has_resource"], true);
    assert!(orders::executes_at_once(&f, &harvest, me, Some(rock)) && !orders::executes_at_once(&f, &harvest, me, Some(ship)));
    let transport = record(&[], &[], &["has_crew"], true);
    assert!(orders::executes_at_once(&f, &transport, me, Some(ship)));
    let go = record(&[], &[], &["ship", "facility", "spatial_object"], true);
    assert!(orders::executes_at_once(&f, &go, me, None) && orders::executes_at_once(&f, &go, me, Some(rock)));
    // A command without a target goes out from the keyboard wherever the cursor is.
    assert!(orders::executes_at_once(&f, &record(&[], &[], &[], false), me, Some(me)));
    // A palette over an object offers only the commands whose dest names one of its flags.
    assert!(orders::dest_allowed(&f, &attack, Some(ship)) && !orders::dest_allowed(&f, &attack, Some(rock)));
}

fn menus(f: &HudFeed, native: &NativeCommands) -> Vec<String> {
    let mut names: Vec<_> = buttons(f, Page::Top, native).into_iter().filter_map(|b| match b.act {
        Act::OpenNativeMenu(id) => native.menu_name(id).map(str::to_owned),
        _ => None,
    }).collect();
    names.sort();
    names
}

#[test]
fn the_orders_formations_and_ai_openers_follow_fixed_rules_not_the_menus_contents() {
    let mut native = NativeCommands { groups: vec!["ai".into(), "formations".into(), "orders".into()], ..Default::default() };
    // A command of the orders menu that a combat-only object passes: the opener still stays shut for it.
    native.commands.insert("pf_alert".into(), NativeCommand {
        odf: "pf_alert.odf".into(), command: "GREEN_ALERT".into(), button: "pf_alert".into(),
        menu: Some("orders".into()), source: vec!["combat".into()], ..Default::default()
    });
    let defs = || vec![
        legacy("pf_post", "starbase", "facility = 1\nalert = 0\n"),
        legacy("pf_gun", "craft", "combat = 1\n"),
        legacy("pf_ship", "craft", "ship = 1\n"),
        legacy("pf_watch", "craft", "alert = 1\n"),
        legacy("pf_mines", "minearray", "ship = 1\n"),
        { let mut world = legacy("pf_world", "planet", "facility = 1\nalert = 0\n"); world.planet_role = Some(sta_content::PlanetRole::Background); world },
    ];
    let units = [(1, "pf_post", ME), (2, "pf_gun", ME), (3, "pf_ship", ME), (4, "pf_watch", ME), (5, "pf_mines", ME), (6, "pf_world", ME)];
    let at = |selected: &[u32]| menus(&feed(Profile::Sta2Classic, defs(), &units, selected), &native);
    assert_eq!(at(&[1]), ["orders"], "a facility opens the orders menu, whatever it holds");
    assert!(at(&[2]).is_empty(), "neither ship nor facility: no orders menu");
    assert_eq!(at(&[3]), ["formations", "orders"]);
    assert_eq!(at(&[2, 3]), ["orders"], "formations: the first selected unit decides");
    assert_eq!(at(&[5]), ["formations"], "a mine field opens no orders menu; the formations menu asks the flag alone");
    assert!(at(&[6]).is_empty(), "nor does a planet");
    assert_eq!(at(&[6, 1]), ["orders"], "one unit that does is enough");
    assert_eq!(at(&[4]), ["ai"]);
    assert_eq!(at(&[2, 4]), ["ai"], "the AI menu: any selected unit");
}

#[test]
fn menu_openers_use_the_engines_fixed_sprite_and_tooltip_names_and_no_label() {
    let native = NativeCommands { groups: vec!["ai".into(), "formations".into(), "orders".into()], ..Default::default() };
    let defs = vec![legacy("pf_ship", "craft", "ship = 1\nalert = 1\n")];
    let f = feed(Profile::Sta2Classic, defs, &[(1, "pf_ship", ME)], &[1]);
    let top = buttons(&f, Page::Top, &native);
    let opener = |menu: &str| {
        top.iter()
            .find(|b| matches!(b.act, Act::OpenNativeMenu(id) if native.menu_name(id) == Some(menu)))
            .unwrap_or_else(|| panic!("{menu} opener"))
    };
    let formations = opener("formations");
    assert_eq!(formations.sprite_names, ["b_form"]);
    assert_eq!(formations.tip, "GUI_CP_SET_FORMATION");
    assert_eq!(formations.verbose.as_deref(), Some("GUI_CP_SET_FORMATION_VTOOLTIP"));
    assert_eq!(opener("orders").sprite_names, ["b_order"]);
    assert_eq!(opener("ai").sprite_names, ["b_aiMenu"]);
    // A missing sprite is an empty cell: the openers carry no text label.
    assert!(["formations", "orders", "ai"].iter().all(|m| opener(m).label.is_empty()));
    // The shared formations opener (no install menu) has the same sprite and tooltip.
    let shared = buttons(&f, Page::Top, &NativeCommands::default());
    let shared = shared.iter().find(|b| b.act == Act::OpenFormations);
    if let Some(shared) = shared {
        assert_eq!(shared.sprite_names, formations.sprite_names);
        assert_eq!(shared.tip, formations.tip);
        assert!(shared.label.is_empty());
    }
}

fn key_app(f: HudFeed, native: NativeCommands, target: EntityId) -> App {
    let mut app = App::new();
    app.add_message::<OrderIssued>()
        .add_message::<Notice>()
        .insert_resource(f)
        .insert_resource(HudState { targeting: Some(TargetMode::Attack), key_pick: true, ..Default::default() })
        .insert_resource(StockState { native, loaded: true, profile: Some(crate::shared::ui_profile::UiProfile::Armada2), ..Default::default() })
        .insert_resource(Aim(Some(AimState {
            cursor: Vec2::ZERO,
            ray: Ray3d::new(Vec3::new(0.0, 100.0, 0.0), Dir3::NEG_Y),
            clip_from_world: Mat4::IDENTITY,
            size: Vec2::new(800.0, 600.0),
        })))
        .insert_resource(HudPointer(false))
        .init_resource::<ghost::PlacementBounds>()
        .init_resource::<crate::ui::cursor::WantedCursor>()
        .init_resource::<CommandQueue>()
        .init_resource::<OrderTargets>()
        .init_resource::<ButtonInput<MouseButton>>()
        .init_resource::<ButtonInput<KeyCode>>();
    app.world_mut().spawn((SimEntity(target), SelectRadius(10.0), GlobalTransform::default()));
    app
}

#[test]
fn an_attack_key_over_an_object_with_hitpoints_attacks_at_once_else_waits_for_a_click() {
    let defs = || vec![
        legacy("pf_ship", "craft", "ship = 1\ncombat = 1\nhas_hitpoints = 1\n"),
        legacy("pf_ghost", "craft", "ship = 1\n"),
    ];
    let units = [(1, "pf_ship", ME), (2, "pf_ship", PlayerId(2)), (3, "pf_ghost", PlayerId(2))];
    let mut native = NativeCommands::default();
    native.commands.insert("attack".into(), NativeCommand {
        odf: "attack.odf".into(), command: "ATTACK".into(), button: "attack".into(),
        dest: vec!["has_hitpoints".into()], needs_target: true, ..Default::default()
    });
    let mut app = key_app(feed(Profile::Sta2Classic, defs(), &units, &[1]), native.clone(), EntityId(2));
    app.world_mut().run_system_once(crate::ui::hud::place_on_click).unwrap();
    assert!(matches!(app.world().resource::<CommandQueue>().0.as_slice(),
        [CommandKind::Order(Order::Attack { units, target: EntityId(2) })] if units == &[EntityId(1)]),
        "{:?}", app.world().resource::<CommandQueue>().0);
    assert!(app.world().resource::<HudState>().targeting.is_none());

    // No hitpoints flag under the cursor: the command waits for a click.
    let mut app = key_app(feed(Profile::Sta2Classic, defs(), &units, &[1]), native, EntityId(3));
    app.world_mut().run_system_once(crate::ui::hud::place_on_click).unwrap();
    assert!(app.world().resource::<CommandQueue>().0.is_empty());
    assert_eq!(app.world().resource::<HudState>().targeting, Some(TargetMode::Attack));
    assert!(!app.world().resource::<HudState>().key_pick);

    // Without the install's command data (no stock palette) the key arms the pick as before.
    let mut app = key_app(feed(Profile::Sta2Classic, defs(), &units, &[1]), NativeCommands::default(), EntityId(2));
    app.world_mut().run_system_once(crate::ui::hud::place_on_click).unwrap();
    assert!(app.world().resource::<CommandQueue>().0.is_empty());
    assert_eq!(app.world().resource::<HudState>().targeting, Some(TargetMode::Attack));
}

/// A command's `sourceNot` keeps it from a unit with the mine flag, and a `source` of the self-destruct flag asks for
/// that flag, which is off unless the unit's ODF sets it (read from the executable, static).
#[test]
fn a_command_list_asks_for_the_self_destruct_and_mine_flags() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let f = feed(profile, vec![
            legacy("pf_plain", "craft", "ship = 1\n"),
            legacy("pf_fuse", "craft", "ship = 1\nSELF_DESTRUCT = 1\n"),
            legacy("pf_mine", "craft", "ship = 1\nSPECIES_MINE = 1\n"),
        ], &[(1, "pf_plain", ME), (2, "pf_fuse", ME), (3, "pf_mine", ME)], &[1, 2, 3]);
        let takes = |record: NativeCommand| [1, 2, 3].map(|id| orders::source_allowed(&f, &record, unit(&f, id)));
        assert_eq!(takes(record(&["self_destruct"], &[], &[], false)), [false, true, false], "{profile:?}");
        assert_eq!(takes(record(&["ship"], &["species_mine"], &[], false)), [true, true, false], "{profile:?}");
    }
}
