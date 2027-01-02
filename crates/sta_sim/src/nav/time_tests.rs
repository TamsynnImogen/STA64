//! ADR 0011 G15: routes are costed by time, a nebula's danger by the lasting damage it leaves.

use std::sync::Arc;

use sta_content::{ContentDb, Profile, Region, RegionKind};
use sta_core::{Fixed, Vec3};

use super::tests::{content_as, gap, go, nebula, sim_with, sphere, v};
use crate::{Sim, WorldSource};

/// What a flight from `from` to `to` did.
#[derive(Debug)]
struct Flight {
    /// Ticks until the order ended (the cap when it did not).
    ticks: u32,
    /// The farthest the craft strayed from the straight line between the two points.
    deviation: f64,
    /// The closest the craft came to `centre`.
    closest: f64,
    /// Turns of more than 15 degrees between headings a third of a second apart.
    bends: u32,
    /// All the turning on the way, degrees.
    turning: f64,
    /// Where it ended.
    end: Vec3,
}

fn heading(a: Vec3, b: Vec3) -> Option<Fixed> {
    let (dx, dz) = (b.x - a.x, b.z - a.z);
    (dx * dx + dz * dz > Fixed::ONE).then(|| crate::kinematics::atan2(dz, dx))
}

/// Fly a cruiser from `from` to `to` for at most `cap` ticks.
fn fly(regions: Vec<Region>, db: Arc<ContentDb>, from: Vec3, to: Vec3, centre: Vec3, cap: u32) -> Flight {
    let mut sim = sim_with(regions, db);
    let (fx, fz) = (to.x - from.x, to.z - from.z);
    let flen = (fx * fx + fz * fz).sqrt();
    // Facing the goal, so the only turns are the route's.
    let key = sim.content().unwrap().key("fx_cruiser").unwrap();
    let ship = sim.spawn_def(key, sta_core::PlayerId(1), from, (fx / flen, fz / flen)).unwrap();
    go(&mut sim, ship, to);
    let (lx, lz, len) = (fx.to_f32() as f64, fz.to_f32() as f64, flen.to_f32() as f64);
    let mut flight = Flight { ticks: cap, deviation: 0.0, closest: f64::MAX, bends: 0, turning: 0.0, end: from };
    let (mut last, mut was) = (from, None::<Fixed>);
    let (pi, limit) = (crate::kinematics::pi(), crate::kinematics::pi() / Fixed::from_int(12));
    for tick in 1..=cap {
        sim.step(&[]);
        let u = sim.unit(ship).unwrap();
        let p = u.pos;
        let (px, pz) = ((p.x - from.x).to_f32() as f64, (p.z - from.z).to_f32() as f64);
        flight.deviation = flight.deviation.max((px * lz - pz * lx).abs() / len);
        flight.closest = flight.closest.min(gap(p, centre));
        if tick % 10 == 0
            && let Some(h) = heading(last, p)
        {
            if let Some(w) = was {
                let d = (h - w).abs();
                let d = d.min(pi + pi - d);
                flight.turning += (d * Fixed::from_int(180) / pi).to_f32() as f64;
                if d > limit {
                    flight.bends += 1;
                }
            }
            was = Some(h);
            last = p;
        }
        if u.target.is_none() && flight.ticks == cap {
            flight.ticks = tick;
        }
        // Two more seconds to come to rest.
        if flight.ticks + 60 <= tick {
            break;
        }
    }
    flight.end = sim.unit(ship).unwrap().pos;
    flight
}

/// A nebula that turns shields and weapons off (back on leaving) and slows a craft to 0.8 of its
/// speed, whose data cost (900) made the planner go round it: it is crossed in a straight line, and
/// sooner than the way round its data cost still gives with `pathingCostAuthoritative = 1`.
#[test]
fn a_harmless_slowing_nebula_is_crossed_nearly_straight_and_sooner() {
    let keys = "effectRadius = 400\npathing_cost = 900\ndisableShields = 1\ndisableWeapons = 1\ncraft_max_speed_fraction = 0.8\n";
    let db = content_as(Profile::Sta2Classic, None, vec![
        nebula("fx_haze", keys),
        nebula("fx_haze_declared", &format!("{keys}pathingCostAuthoritative = 1\n")),
    ]);
    let across = |odf: &str| fly(vec![sphere(RegionKind::Nebula, odf, 0, 1500, 400)], db.clone(), v(0, 0), v(0, 3000), v(0, 1500), 9000);
    let timed = across("fx_haze");
    let declared = across("fx_haze_declared");
    assert!(gap(timed.end, v(0, 3000)) < 20.0, "{timed:?}");
    assert!(gap(declared.end, v(0, 3000)) < 20.0, "{declared:?}");
    assert!(declared.closest > 400.0, "the declared cost goes round: {declared:?}");
    assert!(timed.deviation < 25.0, "timed: {timed:?}");
    assert!(timed.closest < 10.0, "through the middle: {timed:?}");
    assert!(timed.ticks < declared.ticks, "timed {timed:?}, declared {declared:?}");
}

/// A nebula that hurts the hull (here with no `pathing_cost`, which the Armada II family reads
/// as open space) is gone round where a way round exists, flown into when the goal is in it, and
/// crossed when it walls the goal in.
#[test]
fn a_damaging_nebula_is_entered_only_for_a_goal_in_it_or_with_no_way_round() {
    for profile in [Profile::Sta2Classic, Profile::Sta1Classic, Profile::Native] {
        let db = content_as(profile, None, vec![nebula("fx_acid", "effectRadius = 400\ndamageValue = 10\n")]);
        let acid = |x, z| sphere(RegionKind::Nebula, "fx_acid", x, z, 400);
        let round = fly(vec![acid(0, 1500)], db.clone(), v(0, 0), v(0, 3000), v(0, 1500), 9000);
        assert!(round.closest > 400.0, "{profile:?}: entered: {round:?}");
        assert!(gap(round.end, v(0, 3000)) < 20.0, "{profile:?}: {round:?}");

        let inside = fly(vec![acid(0, 1500)], db.clone(), v(0, 0), v(0, 1500), v(0, 1500), 9000);
        assert!(gap(inside.end, v(0, 1500)) < 20.0, "{profile:?}: the goal in it: {inside:?}");

        // Twelve overlapping nebulae round the start: no way out but through.
        let ring: Vec<Region> = [
            (1300, 0), (1126, 650), (650, 1126), (0, 1300), (-650, 1126), (-1126, 650),
            (-1300, 0), (-1126, -650), (-650, -1126), (0, -1300), (650, -1126), (1126, -650),
        ]
        .iter()
        .map(|&(x, z)| acid(x, z))
        .collect();
        let walled = fly(ring, db.clone(), v(0, 0), v(0, 3000), v(0, 1300), 12000);
        assert!(gap(walled.end, v(0, 3000)) < 20.0, "{profile:?}: walled in: {walled:?}");
    }
}

/// An invented scene in the manner of a playtest capture (Armada I): a cruiser crosses a scatter
/// of small nebulae that turn shields, weapons and cloak off and do not slow, whose data cost is
/// nine times open space, past damaging nebulae and stationary asteroid fields to either side. Timed, it flies
/// nearly straight; with the declared costs (the earlier rule) it weaves round the scatter.
#[test]
fn a_capture_like_scatter_of_harmless_nebulae_is_flown_nearly_straight() {
    let veil = "effectRadius = 100\npathing_cost = 900\ndisableShields = 1\ndisableWeapons = 1\ndisableCloak = 1\nhideContents = 1\ncraft_speed_coefficient = 1.0\n";
    let db = content_as(Profile::Sta1Classic, None, vec![
        nebula("fx_veil", veil),
        nebula("fx_veil_declared", &format!("{veil}pathingCostAuthoritative = 1\n")),
        nebula("fx_burn", "effectRadius = 100\npathing_cost = 1500\ndamageValue = 12\ncraft_speed_coefficient = 0.75\n"),
    ]);
    let (from, to) = (v(0, 0), v(-1600, 40));
    // The scatter: two clusters on and beside the line.
    let scatter = [
        (-500, 10), (-620, -60), (-540, 150), (-660, 80), (-1250, -90), (-1060, -230), (-1030, -100), (-1160, -190),
        (-1300, 60), (-1170, -40), (-1010, 70), (-1120, 50), (-1080, 250), (-1190, 170), (-1310, 180), (-1400, 390),
    ];
    let scene = |veil: &str| {
        let mut regions: Vec<Region> = scatter.iter().map(|&(x, z)| sphere(RegionKind::Nebula, veil, x, z, 100)).collect();
        // Damaging nebulae well off the line, and stationary asteroid fields past the goal.
        regions.extend([(120, 600), (-30, 420), (-860, 560)].iter().map(|&(x, z)| sphere(RegionKind::Nebula, "fx_burn", x, z, 100)));
        regions.extend([(-1620, -600), (-1480, -620), (-1900, -440)].iter().map(|&(x, z)| sphere(RegionKind::AsteroidField, "field", x, z, 100)));
        regions
    };
    let timed = fly(scene("fx_veil"), db.clone(), from, to, v(-30, 420), 9000);
    let declared = fly(scene("fx_veil_declared"), db.clone(), from, to, v(-30, 420), 9000);
    for f in [&timed, &declared] {
        assert!(gap(f.end, to) < 20.0, "{f:?}");
        assert!(f.closest > 100.0, "into a damaging nebula: {f:?}");
    }
    assert!(timed.deviation < 25.0, "{timed:?}");
    assert!(timed.bends <= declared.bends && timed.turning < declared.turning, "timed {timed:?}, declared {declared:?}");
    assert!(timed.ticks < declared.ticks, "timed {timed:?}, declared {declared:?}");
}

/// `pathingCostAuthoritative` is read in every profile and only from a nebula's ODF; a class
/// without it is costed by its effects.
#[test]
fn the_declared_cost_switch_is_read_from_the_nebula_odf() {
    let on = nebula("fx_on", "effectRadius = 100\npathing_cost = 900\npathingCostAuthoritative = 1\n");
    let off = nebula("fx_off", "effectRadius = 100\npathing_cost = 900\n");
    assert!(on.nebula_pathing.unwrap().cost_authoritative);
    assert!(!off.nebula_pathing.unwrap().cost_authoritative);
}

/// The planner keeps a bend only where it saves time: round a nebula that slows a little, the
/// cells alone go round its edge, but the bends cost more than the straight crossing loses; round
/// one that slows a lot, the way round is kept whatever the bends cost.
#[test]
fn a_bend_is_kept_only_where_it_saves_time() {
    use super::grid::{Hazard, Hazards, Spec};
    use super::{Cache, Costing, Speeds};
    use crate::spatial::Solid;
    let route = |cost: u32, bend: i32| {
        let hazard = Hazard { shape: Solid::Sphere { centre: v(0, 1500), radius: Fixed::from_int(400) }, cost };
        let mut spec = Spec {
            origin: (0, 0),
            cell: 50,
            width: 1,
            height: 1,
            default_cost: 100,
            body: Fixed::ZERO,
            solids: Vec::new(),
            hazards: Hazards { shared: Arc::from(vec![hazard]), own: Vec::new() },
            area: None,
        };
        super::frame(&mut spec, v(0, 0), v(0, 3000));
        let costing = Costing { speeds: Speeds { impulse: Fixed::from_int(100), warp: Fixed::ZERO, at_warp: false }, bend: Fixed::from_int(bend) };
        super::plan_points(&mut Cache::default(), spec, v(0, 0), v(0, 3000), v(0, 3000), costing)
    };
    // At 0.625 of the speed inside: round its edge is sooner than through, counting cells only.
    assert!(route(160, 0).len() > 1, "{:?}", route(160, 0));
    // A second lost per bend: straight through.
    assert_eq!(route(160, 1), vec![v(0, 3000)]);
    // Ten times slower inside: round it, bends or not.
    assert!(route(1000, 1).len() > 1, "{:?}", route(1000, 1));
}

/// A nebula that kills crew and does no hull damage leaves lasting damage too: it is gone round.
#[test]
fn a_crew_killing_nebula_is_a_danger() {
    let db = content_as(Profile::Sta2Classic, None, vec![nebula("fx_drain", "effectRadius = 400\ndisableCrew = 1\n")]);
    let round = fly(vec![sphere(RegionKind::Nebula, "fx_drain", 0, 1500, 400)], db, v(0, 0), v(0, 3000), v(0, 1500), 9000);
    assert!(round.closest > 400.0, "entered: {round:?}");
    assert!(gap(round.end, v(0, 3000)) < 20.0, "{round:?}");
}

/// A harmless nebula lying in front of a damaging one, its disc overlapping the damaging one's
/// safety margin: the dearer cost holds in the overlap, so no leg of the route enters the margin.
#[test]
fn a_harmless_nebula_in_front_does_not_open_a_dangerous_ones_margin() {
    let db = content_as(Profile::Sta2Classic, None, vec![
        nebula("fx_haze", "effectRadius = 400\ndisableShields = 1\ncraft_max_speed_fraction = 0.8\n"),
        nebula("fx_acid", "effectRadius = 300\ndamageValue = 10\n"),
    ]);
    let regions = vec![sphere(RegionKind::Nebula, "fx_haze", 0, 1300, 400), sphere(RegionKind::Nebula, "fx_acid", 0, 2000, 300)];
    let mut sim = sim_with(regions, db);
    let margin = Fixed::from_int(300) * sim.pathing_rules().nebula_safety;
    assert!(margin > Fixed::from_int(400), "the margin reaches into the harmless disc");
    let key = sim.content().unwrap().key("fx_cruiser").unwrap();
    let ship = sim.spawn_def(key, sta_core::PlayerId(1), v(0, 0), (Fixed::ZERO, Fixed::ONE)).unwrap();
    let to = v(0, 3500);
    let route = sim.capture_leader_route(ship, to, Fixed::ZERO, Fixed::ZERO, false, Default::default());
    assert_eq!(route.last(), Some(&to));
    // Sample every leg; allow one planner cell's rounding.
    let keep = (margin - Fixed::from_int(100)).to_f32() as f64;
    let mut at = v(0, 0);
    for &next in &route {
        for i in 0..=20 {
            let s = Fixed::from_int(i) / Fixed::from_int(20);
            let p = Vec3 { x: at.x + (next.x - at.x) * s, z: at.z + (next.z - at.z) * s, ..at };
            assert!(gap(p, v(0, 2000)) > keep, "into the margin at {p:?}: {route:?}");
        }
        at = next;
    }
}

/// Armada I at warp drops to impulse while turning further than `headingCloseEnoughForWarp`
/// (below 45 degrees), so a bend costs the speed above impulse; with a wider band, or at impulse,
/// it costs nothing.
#[test]
fn an_armada_one_bend_at_warp_costs_the_speed_above_impulse() {
    let _g = crate::kinematics::a1::seam::set(crate::kinematics::a1_tests::params());
    let db = content_as(Profile::Sta1Classic, None, Vec::new());
    let mut sim = sim_with(Vec::new(), db);
    let key = sim.content().unwrap().key("fx_cruiser").unwrap();
    let ship = sim.spawn_def(key, sta_core::PlayerId(1), v(0, 0), (Fixed::ZERO, Fixed::ONE)).unwrap();
    let far = v(0, 20000);
    let costing = |sim: &mut Sim, band: i32| {
        let u = sim.units.get_mut(ship).unwrap();
        u.stats.warp_speed = u.stats.max_speed * Fixed::from_int(4);
        u.stats.too_close_for_warp = Fixed::from_int(100);
        u.stats.heading_close_for_warp = Fixed::from_int(band);
        let u = sim.unit(ship).unwrap().clone();
        (sim.costing(&u, far, true, false), sim.costing(&u, far, true, true))
    };
    let (warp, impulse) = costing(&mut sim, 30);
    assert!(warp.speeds.at_warp && warp.bend > Fixed::ZERO, "{:?}", warp.bend);
    assert!(!impulse.speeds.at_warp && impulse.bend == Fixed::ZERO);
    let (wide, _) = costing(&mut sim, 60);
    assert!(wide.speeds.at_warp && wide.bend == Fixed::ZERO, "a band of 45 degrees or more keeps warp in a bend");
}
