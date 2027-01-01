//! Computer players' build-time and build-cost handicaps ([`super`]). ODFs, header values and
//! costs are invented.

use std::sync::Arc;

use sta_content::{ContentDb, DestroyedCost, MapDef, Profile, Rules};
use sta_core::{Fixed, PlayerId, TeamId, Vec3};

use super::{SKIRMISH_EASY, SKIRMISH_HARD};
use crate::command::{Command, CommandKind, Order};
use crate::economy::Economy;
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, SimEvent, WorldSource};

const HUMAN: PlayerId = PlayerId(0);
const EASY: PlayerId = PlayerId(1);
const MEDIUM: PlayerId = PlayerId(2);
const HARD: PlayerId = PlayerId(3);

const FAMILY: [Profile; 4] = [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];

/// An invented header: each level's build-time and cost factors.
const HEADER: &str = "float EASY_AI_SPEED_HANDICAP = 1.5;\nfloat MEDIUM_AI_SPEED_HANDICAP = 0.4;\n\
    float HARD_AI_SPEED_HANDICAP = 0.25;\nfloat EASY_AI_COST_HANDICAP = 2.0;\n\
    float MEDIUM_AI_COST_HANDICAP = 0.3;\nfloat HARD_AI_COST_HANDICAP = 0.125;\n";

/// Invented ODFs: a yard, a ship and a station, each 20 seconds.
fn odfs() -> Vec<(&'static str, &'static str)> {
    vec![
        ("yard", "classLabel = \"shipyard\"\nbuildTime = 20\nbuildItem0 = \"cruiser\"\n"),
        ("cruiser", "classLabel = \"wingman\"\nship = 1\nbuildTime = 20\ndilithiumCost = 100\nmetalCost = 75\ncrewCost = 7\n"),
        ("outpost", "classLabel = \"starbase\"\nbuildTime = 20\ndilithiumCost = 41\n"),
        ("frigate", "classLabel = \"wingman\"\nbuildTime = 22\n"),
    ]
}

fn content(profile: Profile, header: &str) -> Arc<ContentDb> {
    let files = odfs();
    let stems: Vec<String> = files.iter().map(|(name, _)| (*name).to_owned()).collect();
    let (db, _) = sta_content::odf::load_with(profile, &sta_content::Overrides::default(), &stems, &mut |file, layer| {
        let name = file.trim_end_matches(".odf");
        files.iter().find(|(stem, _)| layer == 0 && *stem == name).map(|(_, text)| (*text).to_owned())
    })
    .unwrap();
    let (rules, warnings) = Rules::from_header(header);
    assert!(warnings.is_empty(), "{warnings:?}");
    Arc::new(db.with_rules(rules))
}

/// A human seat and one computer seat of each level, on `map`.
fn setup(db: &Arc<ContentDb>, map: MapDef, options: GameOptions) -> GameSetup {
    let seat = |id: PlayerId, control| PlayerSetup { id, team: TeamId(id.0), race: "fx".into(), control };
    GameSetup {
        seed: 3,
        map: Arc::new(map),
        content: Arc::clone(db),
        players: vec![
            seat(HUMAN, Control::Human),
            seat(EASY, Control::Ai(SKIRMISH_EASY.into())),
            seat(MEDIUM, Control::Ai("skirmish".into())),
            seat(HARD, Control::RemoteAi(SKIRMISH_HARD.into())),
        ],
        options,
    }
}

fn ticks(sim: &Sim, name: &str, owner: PlayerId) -> u64 {
    let db = sim.content.as_deref().unwrap();
    crate::production::ticks_of(db, db.key(name).unwrap(), &sim.production.build_times(), owner)
}

fn cost(sim: &Sim, name: &str, owner: PlayerId) -> Vec<i64> {
    let db = sim.content.as_deref().unwrap();
    let def = db.unit(db.key(name).unwrap()).unwrap();
    sim.economy.build_cost(owner, &def.build.cost).iter().map(|c| c.to_bits() >> 32).collect()
}

fn mission_map() -> MapDef {
    MapDef { mission: Some("invented".into()), ..MapDef::empty() }
}

#[test]
fn each_computer_level_builds_in_its_handicapped_time() {
    for profile in FAMILY {
        let db = content(profile, HEADER);
        let sim = Sim::from_setup(&setup(&db, MapDef::empty(), GameOptions::default()));
        // 20 seconds is 600 ticks; every item, station or ship.
        for name in ["cruiser", "outpost"] {
            assert_eq!(ticks(&sim, name, HUMAN), 600, "{profile:?} {name}");
            assert_eq!(ticks(&sim, name, EASY), 900, "{profile:?} {name}");
            assert_eq!(ticks(&sim, name, MEDIUM), 240, "{profile:?} {name}");
            assert_eq!(ticks(&sim, name, HARD), 150, "{profile:?} {name}");
        }
        // A scripted mission does not change the build time.
        let mission = Sim::from_setup(&setup(&db, mission_map(), GameOptions::default()));
        assert_eq!(ticks(&mission, "cruiser", HARD), 150, "{profile:?}");
        // The game-setup modifier applies after the handicap, to the items it scales only.
        let half = Sim::from_setup(&setup(&db, MapDef::empty(), GameOptions { build_time_percent: 50, ..GameOptions::default() }));
        assert_eq!(ticks(&half, "cruiser", MEDIUM), 120, "{profile:?}");
        assert_eq!(ticks(&half, "outpost", MEDIUM), 240, "{profile:?}");
        assert_eq!(ticks(&half, "cruiser", HUMAN), 300, "{profile:?}");
    }
}

#[test]
fn the_engine_handicaps_apply_when_the_header_has_none() {
    let db = content(Profile::Sta2Classic, "");
    let sim = Sim::from_setup(&setup(&db, MapDef::empty(), GameOptions::default()));
    let cfg = sta_content::CfgRules::default();
    for (seat, level) in [(EASY, sta_content::AiDifficulty::Easy), (MEDIUM, sta_content::AiDifficulty::Medium), (HARD, sta_content::AiDifficulty::Hard)] {
        let want = sta_core::seconds_to_ticks(f64::from(20.0f32 * cfg.ai_speed_handicap(level)));
        assert_eq!(ticks(&sim, "cruiser", seat), want, "{level:?}");
        let pay = (100.0 * f64::from(cfg.ai_cost_handicap(level))).trunc() as i64;
        assert_eq!(cost(&sim, "cruiser", seat)[0], pay, "{level:?}");
    }
}

#[test]
fn native_takes_no_handicap() {
    let db = content(Profile::Native, HEADER);
    let sim = Sim::from_setup(&setup(&db, MapDef::empty(), GameOptions::default()));
    for seat in [EASY, MEDIUM, HARD] {
        assert_eq!(ticks(&sim, "cruiser", seat), ticks(&sim, "cruiser", HUMAN));
        assert_eq!(cost(&sim, "cruiser", seat), cost(&sim, "cruiser", HUMAN));
    }
}

/// Armada I: one factor on time and cost for the medium and the hard level, none for the easy one and none in a
/// scripted mission; the Armada II family's keys change nothing.
#[test]
fn armada_one_computers_build_faster_and_cheaper_by_one_factor_outside_missions() {
    let header = format!("{HEADER}float MEDIUM_AI_COST_AND_SPEED_HANDICAP = 0.3;\n");
    let db = content(Profile::Sta1Classic, &header);
    let sim = Sim::from_setup(&setup(&db, MapDef::empty(), GameOptions::default()));
    let (_, hard) = sta_content::CfgRules::DEFAULT_AI_COST_AND_SPEED;
    assert_eq!([HUMAN, EASY, MEDIUM].map(|seat| ticks(&sim, "cruiser", seat)), [600, 600, 180]);
    assert_eq!([HUMAN, EASY, MEDIUM].map(|seat| cost(&sim, "outpost", seat)[0]), [41, 41, 12], "12.3, truncated");
    assert_eq!(ticks(&sim, "cruiser", HARD), sta_core::seconds_to_ticks(f64::from(20.0 * hard)));
    assert_eq!(cost(&sim, "outpost", HARD)[0], (41.0 * hard) as i64);
    let back = Sim::from_snapshot(&sim.snapshot(), Some(Arc::clone(&db))).unwrap();
    assert_eq!((back.digest(), ticks(&back, "cruiser", MEDIUM)), (sim.digest(), 180));
    let mission = Sim::from_setup(&setup(&db, mission_map(), GameOptions::default()));
    assert_eq!((ticks(&mission, "cruiser", HARD), cost(&mission, "outpost", HARD)[0]), (600, 41));
}

#[test]
fn computer_seats_pay_truncated_handicapped_costs_outside_missions() {
    for profile in FAMILY {
        let db = content(profile, HEADER);
        let sim = Sim::from_setup(&setup(&db, MapDef::empty(), GameOptions::default()));
        let [d, _, m, _] = [0, 1, 2, 3];
        assert_eq!((cost(&sim, "cruiser", HUMAN)[d], cost(&sim, "cruiser", HUMAN)[m]), (100, 75), "{profile:?}");
        assert_eq!((cost(&sim, "cruiser", EASY)[d], cost(&sim, "cruiser", EASY)[m]), (200, 150), "{profile:?}");
        // 0.3 in single precision is a little above 0.3: 30.000001 and 22.500001, truncated.
        assert_eq!((cost(&sim, "cruiser", MEDIUM)[d], cost(&sim, "cruiser", MEDIUM)[m]), (30, 22), "{profile:?}");
        assert_eq!((cost(&sim, "cruiser", HARD)[d], cost(&sim, "cruiser", HARD)[m]), (12, 9), "{profile:?}");
        assert_eq!(cost(&sim, "outpost", HARD)[d], 5, "{profile:?}");
        // In a scripted mission every seat pays the plain cost.
        let mission = Sim::from_setup(&setup(&db, mission_map(), GameOptions::default()));
        assert_eq!(cost(&mission, "cruiser", HARD), cost(&mission, "cruiser", HUMAN), "{profile:?}");
    }
}

/// A hard computer seat's yard starts the ship for the handicapped cost, keeps the crew cost
/// whole, finishes in the handicapped time and a cancel gives back what it paid.
#[test]
fn a_computer_yard_pays_and_builds_with_its_handicap() {
    let db = content(Profile::Sta2Classic, HEADER);
    let mut sim = Sim::from_setup(&setup(&db, MapDef::empty(), GameOptions::default()));
    let start = [Fixed::from_int(1000), Fixed::ZERO, Fixed::from_int(1000), Fixed::ZERO];
    sim.economy.set_stock(HARD, start);
    sim.economy.set_personnel(HARD, Some(Fixed::from_int(50)), None);
    let yard = sim.spawn_def(db.key("yard").unwrap(), HARD, Vec3::ZERO, (Fixed::ZERO, Fixed::ONE)).unwrap();
    let what = db.key("cruiser").unwrap();
    sim.step(&[Command { player: HARD, seq: 0, kind: CommandKind::Order(Order::Build { builder: yard, what, at: None }) }]);
    let stock = sim.economy.stock_of(HARD);
    assert_eq!((stock[0], stock[2]), (Fixed::from_int(1000 - 12), Fixed::from_int(1000 - 9)));
    let mut built = None;
    for tick in 1..=400u64 {
        let out = sim.step(&[]);
        if out.events.iter().any(|e| matches!(e, SimEvent::Built { builder, .. } if *builder == yard)) {
            built = Some(tick);
            break;
        }
    }
    let built = built.expect("the yard finished the ship");
    assert!((149..=151).contains(&built), "finished after {built} ticks");
}

#[test]
fn the_views_build_cost_equals_what_the_economy_charges_a_computer_seat() {
    let db = content(Profile::Sta2Classic, HEADER);
    let mut sim = Sim::from_setup(&setup(&db, MapDef::empty(), GameOptions::default()));
    // A race that uses no dilithium and pays half its latinum (invented).
    let mut rule = sim.economy.seat_rule(HARD);
    rule.unused[0] = true;
    rule.latinum_scale = Fixed::from_f64(0.5);
    sim.economy.set_seat_rule(HARD, rule);
    let raw: Vec<Fixed> = [100, 41, 75, 9].map(Fixed::from_int).to_vec();
    let charged = sim.economy.build_cost(HARD, &raw);
    assert_eq!(charged[0], Fixed::ZERO, "the unused resource is not charged");
    let view = sim.view();
    assert_eq!(view.build_cost(HARD, &raw), charged);
    for seat in [HUMAN, EASY, MEDIUM] {
        assert_eq!(view.build_cost(seat, &raw), sim.economy.build_cost(seat, &raw));
    }
}

#[test]
fn destroyed_costs_take_the_cost_handicap_unrounded_and_crew_stays_whole() {
    let mut eco = Economy::default();
    let owner = PlayerId(1);
    eco.set_stock(owner, [Fixed::from_int(100); 4]);
    eco.set_personnel(owner, Some(Fixed::from_int(20)), None);
    eco.set_ai_cost(vec![(owner, 0.3f32.to_bits())]);
    let cost = DestroyedCost { resources: [5, 10, -10, 0].map(Fixed::from_int), crew: Fixed::from_int(3) };
    eco.charge_destroyed(None, owner, &cost);
    let stock = eco.stock_of(owner);
    let expect = |paid: f32| Fixed::from_int(100) - Fixed::from_f64(f64::from(paid * 0.3f32));
    assert_eq!(stock[0], expect(5.0), "1.5, not truncated");
    assert_eq!(stock[1], expect(10.0));
    assert_eq!(stock[2], expect(-10.0), "a refund is scaled too");
    assert_eq!(stock[3], Fixed::from_int(100));
    assert_eq!(eco.crew_of(owner), Some(Fixed::from_int(17)));
    // A seat without a handicap pays the plain cost.
    let other = PlayerId(2);
    eco.set_stock(other, [Fixed::from_int(100); 4]);
    eco.charge_destroyed(None, other, &cost);
    assert_eq!(eco.stock_of(other)[0], Fixed::from_int(95));
}

#[test]
fn handicaps_are_saved_and_hashed() {
    let db = content(Profile::Fo4, HEADER);
    let sim = Sim::from_setup(&setup(&db, MapDef::empty(), GameOptions::default()));
    let back = Sim::from_snapshot(&sim.snapshot(), Some(Arc::clone(&db))).unwrap();
    assert_eq!(back.digest(), sim.digest());
    assert_eq!(back.production.ai_build_time_rows(), sim.production.ai_build_time_rows());
    assert_eq!(back.economy.ai_cost_rows(), sim.economy.ai_cost_rows());
    assert_eq!(ticks(&back, "cruiser", HARD), 150);
    // Another level at the same seat is another match.
    let mut other = setup(&db, MapDef::empty(), GameOptions::default());
    other.players[3].control = Control::Ai(SKIRMISH_EASY.into());
    assert_ne!(Sim::from_setup(&other).digest(), sim.digest());
    // A header that leaves every factor at one digests like a match without computer seats.
    let ones = content(Profile::Fo4, "float EASY_AI_SPEED_HANDICAP = 1;\nfloat MEDIUM_AI_SPEED_HANDICAP = 1;\n\
        float HARD_AI_SPEED_HANDICAP = 1;\nfloat EASY_AI_COST_HANDICAP = 1;\nfloat MEDIUM_AI_COST_HANDICAP = 1;\n\
        float HARD_AI_COST_HANDICAP = 1;\n");
    let plain = Sim::from_setup(&setup(&ones, MapDef::empty(), GameOptions::default()));
    assert!(plain.production.ai_build_time_rows().is_empty() && plain.economy.ai_cost_rows().is_empty());
}

fn sliders(ai_build_time_percent: u16, ai_resource_cost_percent: u16, unit_cost_percent: u16) -> GameOptions {
    GameOptions { ai_build_time_percent, ai_resource_cost_percent, unit_cost_percent, ..GameOptions::default() }
}

/// The AI build-time slider scales every computer seat's build time with its level's handicap, in
/// a scripted mission too, and never a human seat's.
#[test]
fn the_ai_build_time_slider_scales_computer_seats_only() {
    for profile in FAMILY {
        let db = content(profile, HEADER);
        // Stock 200 percent is 20 positions of 0.1; the hooks' 50 percent is 0.5.
        let (percent, factor) = if profile == Profile::Sta2Classic { (200, 20.0 * 0.1f32) } else { (50, 0.5) };
        for map in [MapDef::empty(), mission_map()] {
            let plain = Sim::from_setup(&setup(&db, map.clone(), GameOptions::default()));
            let sim = Sim::from_setup(&setup(&db, map, sliders(percent, 100, 100)));
            assert_eq!(ticks(&sim, "cruiser", HUMAN), 600, "{profile:?}");
            for (seat, handicap) in [(EASY, 1.5f32), (MEDIUM, 0.4), (HARD, 0.25)] {
                let want = sta_core::seconds_to_ticks(f64::from(sta_content::build_time::extended_product(f64::from(factor) * f64::from(handicap), 20.0)));
                assert_eq!(ticks(&sim, "cruiser", seat), want, "{profile:?} {seat:?}");
                assert_eq!(ticks(&sim, "outpost", seat), want, "{profile:?} {seat:?}: stations too");
            }
            // Costs do not move.
            assert_eq!(cost(&sim, "cruiser", MEDIUM), cost(&plain, "cruiser", MEDIUM), "{profile:?}");
        }
    }
}

/// The slider, the level's handicap and the seconds are multiplied together and stored as a
/// single once, as the engines' x87 register does: at a 10 percent slider and the engines' own
/// medium handicap, 22 seconds come to just under 1.65 and round to 49 ticks, where rounding the
/// slider-handicap product to a single first would give a little over 1.65 and 50 ticks.
#[test]
fn the_build_time_factors_are_rounded_once_at_the_end() {
    for profile in FAMILY {
        let db = content(profile, "");
        let sim = Sim::from_setup(&setup(&db, MapDef::empty(), sliders(10, 100, 100)));
        assert_eq!(ticks(&sim, "frigate", MEDIUM), 49, "{profile:?}");
        assert_eq!(ticks(&sim, "frigate", HUMAN), 660, "{profile:?}");
        let back = Sim::from_snapshot(&sim.snapshot(), Some(Arc::clone(&db))).unwrap();
        assert_eq!(ticks(&back, "frigate", MEDIUM), 49, "{profile:?}");
        assert_eq!(back.digest(), sim.digest(), "{profile:?}");
    }
}

/// The AI resource-cost slider scales a computer seat's costs with its level's handicap outside a
/// scripted mission, never a human seat's and never the build time.
#[test]
fn the_ai_resource_cost_slider_scales_computer_costs_outside_missions() {
    for profile in FAMILY {
        let db = content(profile, HEADER);
        let sim = Sim::from_setup(&setup(&db, MapDef::empty(), sliders(100, 200, 100)));
        assert_eq!(cost(&sim, "cruiser", HUMAN)[0], 100, "{profile:?}");
        // Easy 2.0 times 2.0; hard 0.125 times 2.0, the product rounded to a single.
        assert_eq!(cost(&sim, "cruiser", EASY)[0], 400, "{profile:?}");
        assert_eq!(cost(&sim, "cruiser", HARD)[0], 25, "{profile:?}");
        assert_eq!(ticks(&sim, "cruiser", EASY), 900, "{profile:?}: the build time stays");
        let mission = Sim::from_setup(&setup(&db, mission_map(), sliders(100, 200, 100)));
        assert_eq!(cost(&mission, "cruiser", EASY), cost(&mission, "cruiser", HUMAN), "{profile:?}");
    }
}

/// The unit cost modifier scales every seat's costs, human or computer, in a scripted mission too;
/// the product with a computer seat's handicap is truncated once; crew is never part of it.
#[test]
fn the_unit_cost_modifier_scales_every_seats_costs() {
    // Stock 5 percent is one position of 0.05 (a little above 0.05 in single precision).
    let db = content(Profile::Sta2Classic, HEADER);
    let sim = Sim::from_setup(&setup(&db, MapDef::empty(), sliders(100, 100, 5)));
    assert_eq!((cost(&sim, "cruiser", HUMAN)[0], cost(&sim, "cruiser", HUMAN)[2]), (5, 3));
    for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let db = content(profile, HEADER);
        let sim = Sim::from_setup(&setup(&db, MapDef::empty(), sliders(100, 100, 150)));
        assert_eq!((cost(&sim, "cruiser", HUMAN)[0], cost(&sim, "cruiser", HUMAN)[2]), (150, 112), "{profile:?}");
        // Easy: 100 × 1.5 × 2.0; medium: 100 × 1.5 × 0.3 (a little above 0.45).
        assert_eq!(cost(&sim, "cruiser", EASY)[0], 300, "{profile:?}");
        assert_eq!(cost(&sim, "cruiser", MEDIUM)[0], 45, "{profile:?}");
        assert_eq!(ticks(&sim, "cruiser", HUMAN), 600, "{profile:?}: the build time stays");
        let mission = Sim::from_setup(&setup(&db, mission_map(), sliders(100, 100, 150)));
        assert_eq!(cost(&mission, "cruiser", HARD)[0], 150, "{profile:?}: no handicap in a mission, the modifier still");
        assert_eq!(cost(&mission, "cruiser", HUMAN)[0], 150, "{profile:?}");
        // The hooks' modifier may reach zero: everything is free.
        let free = Sim::from_setup(&setup(&db, MapDef::empty(), sliders(100, 100, 0)));
        assert!(cost(&free, "cruiser", HUMAN).iter().all(|&c| c == 0), "{profile:?}");
    }
}

/// The destroyed-unit charges take the unit cost modifier times a computer seat's handicap,
/// rounded to a single and not truncated; a human seat takes the modifier alone; crew stays whole.
#[test]
fn destroyed_costs_take_the_unit_cost_modifier() {
    let mut eco = Economy::default();
    let (computer, human) = (PlayerId(1), PlayerId(2));
    for p in [computer, human] {
        eco.set_stock(p, [Fixed::from_int(100); 4]);
        eco.set_personnel(p, Some(Fixed::from_int(20)), None);
    }
    eco.set_ai_cost(vec![(computer, 0.3f32.to_bits())]);
    eco.set_unit_cost(Some(1.5f32.to_bits()));
    let cost = DestroyedCost { resources: [5, 0, -10, 0].map(Fixed::from_int), crew: Fixed::from_int(3) };
    eco.charge_destroyed(None, computer, &cost);
    eco.charge_destroyed(None, human, &cost);
    let m = 1.5f32 * 0.3f32;
    let expect = |paid: f32, m: f32| Fixed::from_int(100) - Fixed::from_f64(f64::from(paid * m));
    assert_eq!(eco.stock_of(computer)[0], expect(5.0, m));
    assert_eq!(eco.stock_of(computer)[2], expect(-10.0, m));
    assert_eq!(eco.stock_of(human)[0], expect(5.0, 1.5));
    assert_eq!(eco.stock_of(human)[2], expect(-10.0, 1.5));
    assert_eq!((eco.crew_of(computer), eco.crew_of(human)), (Some(Fixed::from_int(17)), Some(Fixed::from_int(17))));
}

/// The sliders at their defaults leave every match as it was: no new rows, no modifier, the same
/// digest; Armada I and Native ignore them whatever they hold.
#[test]
fn default_sliders_and_profiles_without_them_change_nothing() {
    for profile in FAMILY.into_iter().chain([Profile::Sta1Classic, Profile::Native]) {
        let db = content(profile, HEADER);
        let before = Sim::from_setup(&setup(&db, MapDef::empty(), GameOptions::default()));
        let explicit = Sim::from_setup(&setup(&db, MapDef::empty(), sliders(100, 100, 100)));
        assert_eq!(explicit.digest(), before.digest(), "{profile:?}");
        assert_eq!(explicit.economy.unit_cost(), None, "{profile:?}");
        if !profile.is_armada2() {
            let moved = Sim::from_setup(&setup(&db, MapDef::empty(), sliders(50, 50, 50)));
            assert_eq!(moved.digest(), before.digest(), "{profile:?}");
            assert_eq!(cost(&moved, "cruiser", HUMAN), cost(&before, "cruiser", HUMAN), "{profile:?}");
            assert_eq!(ticks(&moved, "cruiser", HARD), ticks(&before, "cruiser", HARD), "{profile:?}");
        }
    }
}

/// A match's sliders are saved with it and hashed: a snapshot restores the same factors and
/// digest, and another value is another match.
#[test]
fn the_sliders_are_saved_and_hashed() {
    let db = content(Profile::Fo4, HEADER);
    let sim = Sim::from_setup(&setup(&db, MapDef::empty(), sliders(150, 50, 125)));
    let back = Sim::from_snapshot(&sim.snapshot(), Some(Arc::clone(&db))).unwrap();
    assert_eq!(back.digest(), sim.digest());
    assert_eq!(back.economy.unit_cost(), Some(1.25f32.to_bits()));
    assert_eq!((cost(&back, "cruiser", HUMAN), ticks(&back, "cruiser", HARD)), (cost(&sim, "cruiser", HUMAN), ticks(&sim, "cruiser", HARD)));
    let plain = Sim::from_setup(&setup(&db, MapDef::empty(), GameOptions::default()));
    for other in [sliders(100, 50, 125), sliders(150, 100, 125), sliders(150, 50, 100)] {
        assert_ne!(Sim::from_setup(&setup(&db, MapDef::empty(), other)).digest(), sim.digest());
    }
    assert_ne!(plain.digest(), sim.digest());
    // The view's build cost, which the computer players plan with, follows the modifier too.
    let view = sim.view();
    let raw: Vec<Fixed> = [100, 41, 75, 9].map(Fixed::from_int).to_vec();
    for seat in [HUMAN, EASY, MEDIUM, HARD] {
        assert_eq!(view.build_cost(seat, &raw), sim.economy.build_cost(seat, &raw), "{seat:?}");
    }
}

/// A scripted mission's seats: a human, then idle seats on start locations of the kinds the map
/// data names (medium, easy, hard) and one on none.
fn mission_seats(db: &Arc<ContentDb>, options: GameOptions) -> Sim {
    let mut map = mission_map();
    map.start_levels = vec![
        (1, sta_content::AiDifficulty::Medium),
        (2, sta_content::AiDifficulty::Easy),
        (3, sta_content::AiDifficulty::Hard),
    ];
    let seat = |id: u8, control| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control };
    let players = vec![seat(0, Control::Human), seat(1, Control::Idle), seat(2, Control::Idle), seat(3, Control::Idle), seat(4, Control::Idle)];
    Sim::from_setup(&GameSetup { seed: 3, map: Arc::new(map), content: Arc::clone(db), players, options })
}

#[test]
fn a_missions_own_computer_teams_take_the_level_of_their_start_location() {
    for profile in FAMILY {
        let db = content(profile, HEADER);
        let sim = mission_seats(&db, GameOptions::default());
        let at = |seat: u8| PlayerId(seat);
        assert_eq!(ticks(&sim, "cruiser", at(0)), 600, "{profile:?}: the human seat");
        assert_eq!(ticks(&sim, "cruiser", at(1)), 240, "{profile:?}: medium");
        assert_eq!(ticks(&sim, "cruiser", at(2)), 900, "{profile:?}: easy");
        assert_eq!(ticks(&sim, "cruiser", at(3)), 150, "{profile:?}: hard");
        assert_eq!(ticks(&sim, "cruiser", at(4)), 600, "{profile:?}: no computer start location");
        for seat in 0..5 {
            assert_eq!(cost(&sim, "cruiser", at(seat)), cost(&sim, "cruiser", at(0)), "{profile:?}: costs stay plain in a mission");
        }
        // The slider scales the mission seat too.
        let slow = mission_seats(&db, sliders(if profile == Profile::Sta2Classic { 200 } else { 50 }, 100, 100));
        let factor = if profile == Profile::Sta2Classic { 20.0 * 0.1f32 } else { 0.5 };
        assert_eq!(ticks(&slow, "cruiser", at(1)), sta_core::seconds_to_ticks(f64::from(20.0f32 * (factor * 0.4))), "{profile:?}");
        // Saved and hashed like the other rows.
        let back = Sim::from_snapshot(&sim.snapshot(), Some(Arc::clone(&db))).unwrap();
        assert_eq!(back.digest(), sim.digest(), "{profile:?}");
        assert_eq!(ticks(&back, "cruiser", at(1)), 240, "{profile:?}");
    }
}

#[test]
fn a_missions_start_location_levels_change_nothing_in_armada_one_and_native() {
    for profile in [Profile::Sta1Classic, Profile::Native] {
        let db = content(profile, HEADER);
        let sim = mission_seats(&db, GameOptions::default());
        for seat in 1..4 {
            assert_eq!(ticks(&sim, "cruiser", PlayerId(seat)), ticks(&sim, "cruiser", PlayerId(0)), "{profile:?}");
        }
    }
}
