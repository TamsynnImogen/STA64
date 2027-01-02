//! What a computer player takes from its plan's build list: the freighters among its rows, rows that nobody can ever
//! pay for, and what the plan asks of each resource. Over the fake content (made up for tests: no game data).

use std::sync::Arc;

use sta_content::{BuildItem, ContentDb, DefRef, Profile};
use sta_core::{ContentKey, EntityId, Fixed, PlayerId, TeamId, Vec3};
use sta_sim::attrs::SeatView;
use sta_sim::command::{CommandKind, Order};
use sta_sim::view::{CostRule, PlayerView, UnitFlags, UnitView, WorldView};

use super::{Params, SkirmishConfig, SkirmishController};

const ME: PlayerId = PlayerId(0);
const FAMILY: [Profile; 4] = [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];

/// One look at the world by a seat whose base builds freighters (400 dilithium), frigates (250) and cruisers (600).
struct Look {
    profile: Profile,
    /// The build list: class and count.
    rows: Vec<(&'static str, i32)>,
    miners: usize,
    frigates: usize,
    dilithium: i32,
    /// What the one moon has left.
    left: i32,
    /// A second yard, which builds frigates and cruisers only.
    yard: bool,
    refits: bool,
    /// The base is still under construction.
    base_unfinished: bool,
    /// The seat's officer limit; `None`: no limit.
    officer_limit: Option<i32>,
    /// The seat's cost handicap.
    factor: Option<f32>,
    /// The rules header of the content; `None`: the builder's own rules.
    header: Option<&'static str>,
}

impl Look {
    fn new(profile: Profile, rows: &[(&'static str, i32)]) -> Self {
        Self { profile, rows: rows.to_vec(), miners: 0, frigates: 0, dilithium: 10_000, left: 5_000, yard: false, refits: false, base_unfinished: false, officer_limit: None, factor: None, header: None }
    }

    fn miners(self, miners: usize) -> Self {
        Self { miners, ..self }
    }

    fn frigates(self, frigates: usize) -> Self {
        Self { frigates, ..self }
    }

    fn dilithium(self, dilithium: i32) -> Self {
        Self { dilithium, ..self }
    }

    /// The classes the seat orders, by yard, and the dilithium its plan asks for.
    fn plan(&self) -> (Vec<String>, Option<Fixed>) {
        let fake = sta_content::fake::db();
        let mut b = ContentDb::builder().profile(self.profile).features(fake.features().clone());
        for weapon in fake.weapons() { b = b.weapon(weapon.clone()); }
        for mut unit in fake.units().cloned() {
            if unit.odf == "fx_station" {
                unit.build.list = ["fx_miner", "fx_frigate", "fx_cruiser"].map(DefRef::new).to_vec();
            }
            if self.refits {
                if matches!(unit.odf.as_str(), "fx_station" | "fx_yard") {
                    unit.build.list.retain(|i| i.odf != "fx_cruiser");
                }
                if unit.odf == "fx_yard" {
                    unit.refit_yard = true;
                    unit.launch = Some(sta_content::LaunchPoint {
                        offset: (Fixed::ZERO, Fixed::ZERO), dir: (Fixed::ZERO, Fixed::ONE),
                        height: Fixed::ZERO, clear: Fixed::ONE, node: Some("bay".into()),
                    });
                } else if unit.odf == "fx_frigate" {
                    unit.refit_items.push(DefRef::new("fx_cruiser"));
                }
            }
            // Officers: the cruiser takes 4, the others none.
            if unit.odf != "fx_cruiser" {
                unit.build.officers = Fixed::ZERO;
            }
            b = b.unit(unit);
        }
        let db = b.build().unwrap();
        let db = Arc::new(match self.header {
            Some(header) => db.with_rules(sta_content::Rules::from_header(header).0),
            None => db,
        });
        let key = |name: &str| db.key(name).unwrap();
        let build_list = self.rows.iter()
            .map(|&(unit, count)| BuildItem { unit: unit.into(), count: Fixed::from_int(count), base: None, max: None, tech_level: None })
            .collect();
        let cfg = SkirmishConfig {
            player: ME, race: "fx".into(), content: Arc::clone(&db), home: Vec3::ZERO, enemy_starts: Vec::new(),
            nodes: Vec::new(), map: None, seed: 1, params: Params { build_list, ..Params::default() },
        };
        let me = PlayerView {
            crew: None, id: ME, team: TeamId(0),
            resources: vec![Fixed::from_int(self.dilithium), Fixed::ZERO, Fixed::ZERO, Fixed::ZERO],
            officers: [Fixed::ZERO, Fixed::from_int(self.officer_limit.unwrap_or(0))], eliminated: false, relations: Vec::new(),
        };
        let unit = |id: usize, def: ContentKey| UnitView {
            id: EntityId(id as u32), def, owner: ME, pos: Vec3::ZERO, heading: (Fixed::ONE, Fixed::ZERO),
            speed: Fixed::ZERO, hull: [Fixed::ONE; 2], shields: [[Fixed::ZERO; 2]; 4], crew: None, energy: None,
            autonomy: None, flags: UnitFlags::SELECTABLE, progress: None,
        };
        let mut units = vec![unit(1, key("fx_station"))];
        if self.base_unfinished {
            units[0].progress = Some(Fixed::from_bits(Fixed::ONE.to_bits() / 2));
        }
        if self.yard {
            units.push(unit(2, key("fx_yard")));
        }
        units.extend((0..self.miners).map(|n| unit(10 + n, key("fx_miner"))));
        units.extend((0..self.frigates).map(|n| unit(100 + n, key("fx_frigate"))));
        let mut view = WorldView { units, ..WorldView::default() };
        view.mission_cargo.nodes = vec![(EntityId(500), [Fixed::from_int(self.left), Fixed::ZERO, Fixed::ZERO, Fixed::ZERO])];
        view.attrs.seats = vec![SeatView { player: ME, officer_limit: self.officer_limit.map(Fixed::from_int), ..SeatView::default() }];
        if let Some(factor) = self.factor {
            view.cost_rules = vec![CostRule { player: ME, latinum_scale: Fixed::ONE, unused: vec![false; 4], factor: Some(factor.to_bits()), unit_cost: None, crew_free: false }];
        }
        let mut ai = SkirmishController::new(cfg);
        let mut out = Vec::new();
        ai.plan(&view, &me, &mut out, true);
        let ordered = out.iter().filter_map(|c| match c.kind {
            CommandKind::Order(Order::Build { what, .. }) => db.name(what).map(str::to_string),
            CommandKind::Order(Order::Refit { source, what }) => db.name(what).map(|n| format!("refit {} to {n}", source.0)),
            _ => None,
        }).collect();
        let asked = out.iter().find_map(|c| match c.kind { CommandKind::ResourcePlan(plan) => Some(plan.costs[0]), _ => None });
        (ordered, asked)
    }

    fn orders(&self) -> Vec<String> {
        self.plan().0
    }
}

/// In the Armada II family a freighter is a row of the build list like any other class, and each row asks for its number
/// on top of the rows before it (read from the executable, static). The other games keep three of them and build them
/// before the list.
#[test]
fn freighters_come_from_the_build_list_in_its_order() {
    let rows = [("fx_frigate", 1), ("fx_miner", 2), ("fx_miner", 3), ("fx_cruiser", 1)];
    for profile in FAMILY {
        let look = |miners, frigates| Look::new(profile, &rows).miners(miners).frigates(frigates).orders();
        assert_eq!(look(1, 0), ["fx_frigate"], "{profile:?}: the list's first row comes first");
        for miners in 1..5 {
            assert_eq!(look(miners, 1), ["fx_miner"], "{profile:?}: {miners} of 2 and 3 more");
        }
        assert_eq!(look(5, 1), ["fx_cruiser"], "{profile:?}");
    }
    for profile in [Profile::Sta1Classic, Profile::Native] {
        let look = |miners, frigates| Look::new(profile, &rows).miners(miners).frigates(frigates).orders();
        assert_eq!(look(2, 0), ["fx_miner"], "{profile:?}: three are kept");
        assert_eq!(look(3, 0), ["fx_frigate"], "{profile:?}");
        assert_eq!(look(3, 1), ["fx_cruiser"], "{profile:?}: the list's freighters are not counted");
    }
}

/// The list may name no freighter, or name one after a row the seat cannot pay without one: a seat without a freighter
/// builds one first. With nothing left to mine it does not wait for that one.
#[test]
fn a_seat_without_a_freighter_builds_one_before_its_list() {
    for profile in FAMILY {
        for rows in [&[("fx_cruiser", 1)][..], &[("fx_cruiser", 1), ("fx_miner", 4)]] {
            let look = Look::new(profile, rows);
            assert_eq!(look.orders(), ["fx_miner"], "{profile:?} {rows:?}");
            assert_eq!(look.miners(1).orders(), ["fx_cruiser"], "{profile:?} {rows:?}: then the list");
        }
        // 300 pays a frigate and no freighter.
        let mut poor = Look::new(profile, &[("fx_frigate", 1)]).dilithium(300);
        assert!(poor.orders().is_empty(), "{profile:?}: it saves for the freighter");
        poor.left = 0;
        assert_eq!(poor.orders(), ["fx_frigate"], "{profile:?}: a freighter would find nothing");
    }
}

/// A seat without a freighter that cannot pay one yet keeps its price: the other yard does not spend it on the list.
#[test]
fn the_price_of_the_first_freighter_is_kept_from_the_other_yard() {
    for profile in FAMILY {
        let look = |dilithium, left| Look { yard: true, left, ..Look::new(profile, &[("fx_frigate", 1)]).dilithium(dilithium) }.orders();
        assert!(look(300, 5_000).is_empty(), "{profile:?}: 300 would pay a frigate at the yard and is kept for the freighter");
        assert_eq!(look(300, 0), ["fx_frigate"], "{profile:?}: nothing to mine, nothing to keep it for");
        assert_eq!(look(700, 5_000).first().map(String::as_str), Some("fx_miner"), "{profile:?}: the freighter first");
        // Only a finished yard that can build the freighter now holds the price back.
        let unfinished = Look { yard: true, base_unfinished: true, ..Look::new(profile, &[("fx_frigate", 1)]).dilithium(300) };
        assert_eq!(unfinished.orders(), ["fx_frigate"], "{profile:?}: no yard for the freighter yet, the side spends");
    }
}

/// A list that asks for more freighters than anybody needs, or for some when the moons are empty, does not hold up the
/// rows after it, nor what the plan asks of each resource.
#[test]
fn freighter_rows_are_passed_over_at_the_cap_and_with_nothing_to_mine() {
    let rows = [("fx_miner", 50), ("fx_cruiser", 1)];
    let n = Fixed::from_int;
    for profile in FAMILY {
        let look = |miners, left| Look { left, ..Look::new(profile, &rows).miners(miners) }.plan();
        assert_eq!(look(11, 5_000), (vec!["fx_miner".into()], Some(n(50 * 400 + 600))), "{profile:?}");
        assert_eq!(look(12, 5_000), (vec!["fx_cruiser".into()], Some(n(600))), "{profile:?}: STA64's cap");
        assert_eq!(look(2, 0), (vec!["fx_cruiser".into()], Some(n(600))), "{profile:?}: nothing left to mine");
    }
}

/// While the next row of a yard is a freighter the seat cannot pay yet, the other yard builds no warships beyond the
/// list, up to three freighters; from there on it does, so the list's freighters cannot stop it for good.
#[test]
fn warships_beyond_the_list_wait_for_the_first_freighters_only() {
    for profile in FAMILY {
        let look = |rows: &[(&'static str, i32)], miners| {
            Look { yard: true, ..Look::new(profile, rows).miners(miners).dilithium(300) }.orders()
        };
        assert!(look(&[("fx_miner", 9)], 2).is_empty(), "{profile:?}: 300 is saved for the freighter");
        assert_eq!(look(&[("fx_miner", 9)], 3), ["fx_frigate"], "{profile:?}");
        assert_eq!(look(&[("fx_miner", 1)], 1), ["fx_frigate"], "{profile:?}: the list is met");
    }
}

/// An officer limit of 0 is a limit: what needs officers is passed over for good instead of ordered again and again,
/// and the rest of the list goes on. Without a limit it is built.
#[test]
fn a_limit_of_no_officers_passes_over_what_needs_some() {
    let rows = [("fx_cruiser", 1), ("fx_frigate", 1)];
    for profile in [Profile::Native, Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let look = |officer_limit| Look { officer_limit, ..Look::new(profile, &rows).miners(3) }.orders();
        assert_eq!(look(None), ["fx_cruiser"], "{profile:?}: no limit");
        assert_eq!(look(Some(4)), ["fx_cruiser"], "{profile:?}: room for it");
        assert!(look(Some(3)).is_empty(), "{profile:?}: it waits for a free officer");
        assert_eq!(look(Some(0)), ["fx_frigate"], "{profile:?}: there will be none");
    }
    // Nor does the plan's cursor stay at such a row.
    let look = |officer_limit| Look { officer_limit, ..Look::new(Profile::Sta2Classic, &rows).miners(3) }.plan().1;
    assert_eq!(look(None), Some(Fixed::from_int(600 + 250)));
    assert_eq!(look(Some(0)), Some(Fixed::from_int(250)));
}

/// A class whose price is above what the side's store can hold is never paid: the seat passes it over, in its list and
/// as its first freighter, without waiting for it and without keeping money back for it, and the plan asks nothing for
/// it. Before: it waited for that price for good.
#[test]
fn a_price_above_the_store_maximum_is_passed_over() {
    const ROOMY: &str = "int MAX_DILITHIUM = 100000;\n";
    let rows = [("fx_cruiser", 1), ("fx_frigate", 1)];
    for profile in FAMILY {
        // A cruiser is 600.
        let look = |header| Look { header: Some(header), ..Look::new(profile, &rows).miners(3) }.plan();
        assert_eq!(look(ROOMY), (vec!["fx_cruiser".into()], Some(Fixed::from_int(600 + 250))), "{profile:?}: room for it");
        assert_eq!(look("int MAX_DILITHIUM = 600;\n").0, ["fx_cruiser"], "{profile:?}: a full store pays it");
        assert_eq!(look("int MAX_DILITHIUM = 599;\n"), (vec!["fx_frigate".into()], Some(Fixed::from_int(250))), "{profile:?}: no store ever holds it");
        // A freighter is 400, a frigate 250: with 300 the seat saves for its first freighter, unless it can never pay one.
        let first = |header, yard| Look { header: Some(header), yard, ..Look::new(profile, &[("fx_frigate", 1)]).dilithium(300) }.orders();
        for yard in [false, true] {
            assert!(first(ROOMY, yard).is_empty(), "{profile:?} {yard}: it saves for the freighter");
            assert_eq!(first("int MAX_DILITHIUM = 399;\n", yard), ["fx_frigate"], "{profile:?} {yard}: nothing to save for");
        }
        // The price is the one the seat pays: at half cost the cruiser fits again.
        let cheap = Look { header: Some("int MAX_DILITHIUM = 599;\n"), factor: Some(0.5), ..Look::new(profile, &rows).miners(3) };
        assert_eq!(cheap.orders(), ["fx_cruiser"], "{profile:?}: the handicapped price");
    }
}

/// What the plan asks of each resource counts what the seat pays, its cost handicap included (read from the executable,
/// static). A plan that costs nothing asks for nothing, and the seat goes on building.
#[test]
fn the_resource_plan_counts_the_handicapped_costs() {
    for profile in FAMILY {
        let look = |factor| Look { factor, ..Look::new(profile, &[("fx_frigate", 2), ("fx_cruiser", 1)]).miners(1) }.plan();
        let n = Fixed::from_int;
        assert_eq!(look(None).1, Some(n(2 * 250 + 600)), "{profile:?}");
        assert_eq!(look(Some(0.5)).1, Some(n(2 * 125 + 300)), "{profile:?}");
        assert_eq!(look(Some(0.0)), (vec!["fx_frigate".into()], Some(Fixed::ZERO)), "{profile:?}: all free");
    }
}

#[test]
fn build_list_can_request_a_refit_at_an_owned_yard() {
    let mut look = Look::new(Profile::Fo4, &[("fx_cruiser", 1)]).frigates(1).miners(1);
    look.yard = true;
    look.refits = true;
    assert!(look.orders().iter().any(|s| s == "refit 100 to fx_cruiser"));
    look.refits = false;
    assert!(look.orders().iter().all(|s| !s.starts_with("refit ")));
}
