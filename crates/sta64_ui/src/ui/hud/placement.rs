//! Where the placement ghost stands and whether the site is legal (SIM-62).
//!
//! One pure entry for the building ghost and the click that confirms it: the
//! general build-site rule ([`sta_sim::production::site::check_site`]) for an
//! ordinary structure, and for an orbital station (class `p_mining`) the orbit
//! slot of the planet under the cursor ([`sta_sim::production::orbit`]), which
//! is also the position the sim gives the station. The sim applies the same
//! functions to the order, so the ghost and the sim cannot disagree.

use sta_sim::production::orbit::{self, OrbitError};
use sta_sim::production::site::{self, SiteError};
use sta_sim::{ContentKey, EntityId, Fixed, Vec3, WorldView};
use sta_content::ContentDb;

/// What the ghost shows for a cursor point.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GhostSite {
    /// Where the ghost stands: the cursor point, or the orbit slot it snaps to.
    pub at: Vec3,
    /// Unit vector in XZ, `(x, z)`: the way the building faces (+z when the
    /// rule gives it no direction; an orbital station faces away from its planet).
    pub heading: (Fixed, Fixed),
    /// `Ok` when the site is legal. A refused orbit reads as
    /// [`SiteError::Blocked`] so existing red tint and message apply; `orbit`
    /// has the reason.
    pub status: Result<(), SiteError>,
    /// For an orbital station: its slot or why there is none; `None` otherwise.
    pub orbit: Option<Result<orbit::Slot, OrbitError>>,
    /// The site is good for the class (`beneficialBuild`) and is shown so.
    pub beneficial: bool,
}

/// The regions of a map that still stand: a nebula a mission removed keeps no site away, as in the sim.
pub fn standing_regions<'a>(view: &'a WorldView, regions: &'a [sta_content::Region]) -> impl Iterator<Item = (usize, &'a sta_content::Region)> {
    regions.iter().enumerate().filter(|&(index, _)| {
        !view.region_rows.iter().any(|&(row, state)| row as usize == index && state.removed)
    })
}

/// Whether a site at `at` is good for `what`, `(for the sim, for the eye)`: the first refuses the site
/// ([`site::suits`]), the second colours the footprint. The Fleet Operations 4 hook colours it only where the keys do
/// not force it; the 3.x and Roots hooks always (read from the hooks, static).
fn beneficial(db: &ContentDb, view: &WorldView, what: ContentKey, builder: EntityId, at: Vec3) -> (bool, bool) {
    let (Some(rule), Some(owner)) = (site::Beneficial::of(db, what), view.unit(builder).map(|unit| unit.owner)) else {
        return (true, false);
    };
    let good = rule.good(at, site::beneficial_objects(view, owner));
    let shown = match db.profile() {
        sta_content::Profile::FleetOps4 => !rule.force,
        sta_content::Profile::Fo3 | sta_content::Profile::Fo4 => true,
        sta_content::Profile::Sta1Classic | sta_content::Profile::Sta2Classic | sta_content::Profile::Native => false,
    };
    (good || !rule.force, good && shown)
}

/// The ghost's pose and status for `what` with the cursor on the ground at
/// `cursor`, `builder` left out of the obstacles. `bounds` is the map's
/// playable volume (`None`: unbounded).
pub fn ghost_site(
    db: &ContentDb,
    bounds: Option<&(Vec3, Vec3)>,
    view: &WorldView,
    what: ContentKey,
    builder: EntityId,
    cursor: Vec3,
) -> GhostSite {
    ghost_site_with_context(db, bounds, view, what, builder, cursor, 0, &[], &[])
}

/// Includes typed map regions and live pending reservations, which are not
/// serialized into WorldView. Geometry is shared with authoritative admission.
#[allow(clippy::too_many_arguments)]
pub fn ghost_site_with_context(
    db: &ContentDb,
    bounds: Option<&(Vec3, Vec3)>,
    view: &WorldView,
    what: ContentKey,
    builder: EntityId,
    cursor: Vec3,
    turns: u8,
    regions: &[sta_content::Region],
    production: &[sta_sim::production::view::ProductionView],
) -> GhostSite {
    let facing = site::cardinal_heading(turns);
    // The depth the match counts, as the sim tests the site by it.
    let depth = view.attrs.map_depth;
    let pending: Vec<_> = production
        .iter()
        .filter(|row| row.builder != builder)
        .filter_map(|row| {
            let evolves = view.unit(row.builder).and_then(|u| db.unit(u.def)).is_some_and(sta_content::UnitDef::is_evolver);
            let site = row.site.as_ref().filter(|site| {
                site.entity.is_none()
                    && db.unit(site.def).is_some_and(|def| {
                        if evolves {
                            def.is_starbase
                        } else {
                            row.jobs.first().is_some_and(|job| !job.started)
                                && sta_sim::world::EntityKind::of_def(def) == sta_sim::world::EntityKind::Station
                        }
                    })
            })?;
            // Only a craft still on its way needs room to come to its site.
            let on_its_way = row.jobs.first().is_some_and(|job| !job.started);
            let builder = view.unit(row.builder).filter(|_| on_its_way).map_or(ContentKey::NONE, |unit| unit.def);
            Some((builder, site))
        })
        .collect();
    let orbit = if db.unit(what).is_some_and(orbit::is_orbital) {
        let (planets, mut orbiters) = orbit::from_view(db, view);
        orbiters.extend(
            pending
                .iter()
                .filter(|(_, site)| db.unit(site.def).is_some_and(orbit::is_orbital))
                .map(|(_, site)| site.pos),
        );
        Some(orbit::snap(&planets, &orbiters, cursor))
    } else {
        None
    };
    // The orbit asks for nothing but a free slot, as the sim does.
    match orbit {
        Some(Ok(slot)) => return GhostSite { at: slot.at, heading: slot.heading, status: Ok(()), orbit, beneficial: false },
        Some(Err(_)) => return GhostSite { at: cursor, heading: facing, status: Err(SiteError::Blocked), orbit, beneficial: false },
        None => {}
    }
    let (at, heading) = (site::aligned(db, what, cursor), facing);
    let others = view
        .units
        .iter()
        .filter(|unit| unit.id != builder)
        .filter(|unit| {
            db.unit(unit.def).is_some_and(|def| {
                sta_sim::world::EntityKind::of_def(def) != sta_sim::world::EntityKind::Projectile
            })
        })
        .filter_map(|unit| site::obstacle(db, unit.def, unit.pos, unit.heading, depth));
    let reserved = pending.iter().map(|&(builder, pending)| {
        site::reserved_by(db, builder, pending.def, pending.pos, pending.heading, depth)
    });
    let (suits, beneficial) = beneficial(db, view, what, builder, at);
    let status = site::check_candidate(
        bounds,
        site::candidate(db, what, at, heading, depth).for_builder(db, view.unit(builder).map_or(ContentKey::NONE, |unit| unit.def), at),
        others
            .chain(reserved)
            .chain(regions.iter().filter_map(|region| site::region_obstacle(db, region)))
            .chain(view.retained_footprints.iter().copied().map(site::Obstacle::from)),
    );
    let status = if suits { status } else { Err(SiteError::Unsuited) };
    GhostSite {
        at,
        heading,
        status,
        orbit,
        beneficial: beneficial && status.is_ok(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sta_content::{ContentDb, MoveStats, Region, RegionKind, RegionShape, UnitDef};
    use sta_sim::command::{Command, CommandKind, Edit, Order};
    use sta_sim::setup::{Control, GameOptions, GameSetup, PlayerSetup};
    use sta_sim::{PlayerId, Sim, SimEvent, TeamId, WorldSource};
    use std::sync::Arc;

    fn v(x: i32, z: i32) -> Vec3 {
        Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::from_int(z) }
    }

    fn world() -> (Sim, Arc<ContentDb>, EntityId) {
        world_with(&[1000])
    }

    fn world_with(planets: &[i32]) -> (Sim, Arc<ContentDb>, EntityId) {
        world_with_regions(planets, Vec::new())
    }

    fn world_with_regions(planets: &[i32], regions: Vec<Region>) -> (Sim, Arc<ContentDb>, EntityId) {
        world_in(planets, regions, sta_content::fake::db().profile(), sta_content::MapDepth::Normal)
    }

    fn world_in(planets: &[i32], regions: Vec<Region>, profile: sta_content::Profile, depth: sta_content::MapDepth) -> (Sim, Arc<ContentDb>, EntityId) {
        world_of(content(profile, None), planets, regions, depth)
    }

    /// `relay`: whether the `fx_relay` that `fx_station` is good for forces the rule; `None`: no such class.
    fn content(profile: sta_content::Profile, relay: Option<bool>) -> Arc<ContentDb> {
        let fake = sta_content::fake::db();
        let mut rig = UnitDef::new("fx_rig", "constructionrig");
        rig.race = "fx".into();
        rig.movement = MoveStats::from_f32(140.0, 1.0, 1.0, 1.0, 0.2);
        let mut orbital = UnitDef::new("fx_orbital", "p_mining");
        orbital.orbit_time = Some(Fixed::from_int(120));
        let mut planet = UnitDef::new("fx_world", "planet");
        planet.radius = Fixed::from_int(200);
        planet.resource = Some(2);
        planet.can_have_orbital_station = true;
        let mut b = ContentDb::builder().profile(profile).features(fake.features().clone()).unit(rig).unit(orbital).unit(planet);
        for w in fake.weapons() {
            b = b.weapon(w.clone());
        }
        for u in fake.units() {
            b = b.unit(u.clone());
        }
        if let Some(force) = relay {
            let text = format!("classLabel = \"research\"\nbeneficialBuild = \"fx_station\"\nbeneficialBuildRadius = 400\nbeneficialBuildForce = {}\n", u8::from(force));
            let mut relay = UnitDef::new("fx_relay", "research");
            relay.raw = Arc::new(sta_odf::resolve("fx_relay", &mut |_| Some(text.clone())).unwrap());
            relay.hull = Fixed::from_int(100);
            b = b.unit(relay);
        }
        Arc::new(b.build().unwrap())
    }

    fn world_of(db: Arc<ContentDb>, planets: &[i32], regions: Vec<Region>, depth: sta_content::MapDepth) -> (Sim, Arc<ContentDb>, EntityId) {
        let seat = |id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control: Control::Human };
        let mut map = sta_content::MapDef::empty();
        map.regions = regions;
        let mut setup = GameSetup {
            seed: 1,
            map: Arc::new(map),
            content: db.clone(),
            players: vec![seat(0), seat(1)],
            options: GameOptions::default(),
        };
        setup.options.map_depth = depth;
        let mut sim = Sim::from_setup(&setup);
        let mut spawn = |odf: &str, at| {
            let id = sim.units.next_id();
            let e = Edit::Spawn { odf: db.key(odf).unwrap(), player: PlayerId(0), pos: at, heading: (Fixed::ZERO, Fixed::ONE) };
            sim.step(&[Command { player: PlayerId::BENCH, seq: 0, kind: CommandKind::Edit(e) }]);
            id
        };
        for &x in planets {
            spawn("fx_world", v(x, 0));
        }
        let rig = spawn("fx_rig", v(0, 0));
        (sim, db, rig)
    }

    fn spawn_at(sim: &mut Sim, db: &ContentDb, odf: &str, at: Vec3) -> EntityId {
        let id = sim.units.next_id();
        sim.step(&[Command { player: PlayerId::BENCH, seq: 0, kind: CommandKind::Edit(Edit::Spawn {
            odf: db.key(odf).unwrap(), player: PlayerId(0), pos: at,
            heading: (Fixed::ZERO, Fixed::ONE),
        }) }]);
        assert!(sim.unit(id).is_some());
        id
    }

    fn fund(sim: &mut Sim) {
        sim.step(&[Command { player: PlayerId::BENCH, seq: 1,
            kind: CommandKind::Edit(Edit::Cargo(PlayerId(0), 0, Fixed::from_int(9999))) }]);
    }

    fn build(sim: &mut Sim, rig: EntityId, what: ContentKey, at: Vec3) -> bool {
        let out = sim.step(&[Command { player: PlayerId(0), seq: 2,
            kind: CommandKind::Order(Order::Build { builder: rig, what, at: Some(at) }) }]);
        !out.events.iter().any(|e| matches!(e, SimEvent::Rejected { .. }))
    }

    /// Steps until `n` stations of `what` exist and returns where they stand at that tick. A site is
    /// built where the ghost showed, then (once finished) circles its planet (SIM-65): the promise is
    /// about the site, so it is read the tick the site appears, still under construction.
    fn sites(sim: &mut Sim, what: ContentKey, n: usize) -> Vec<(Vec3, (Fixed, Fixed))> {
        for _ in 0..3000 {
            let found: Vec<_> = sim.view().units.iter().filter(|u| u.def == what).map(|u| (u.pos, u.heading, u.progress)).collect();
            if found.len() >= n {
                assert!(found.iter().any(|f| f.2.is_some()), "read while the new site is under construction");
                return found.into_iter().map(|f| (f.0, f.1)).collect();
            }
            sim.step(&[]);
        }
        panic!("no site appeared");
    }

    #[test]
    fn an_orbital_station_snaps_over_a_planet_and_is_refused_elsewhere() {
        let (sim, db, rig) = world();
        let (view, what) = (sim.view(), db.key("fx_orbital").unwrap());
        let g = ghost_site(&db, None, &view, what, rig, v(1100, 0));
        assert_eq!(g.status, Ok(()));
        assert_eq!(g.at, v(1275, 0), "the bearing of the cursor, radius 200 + 75 from the centre");
        assert_eq!(g.heading, (Fixed::ONE, Fixed::ZERO), "facing away from the planet");
        let open = ghost_site(&db, None, &view, what, rig, v(3000, 3000));
        assert_eq!((open.status, open.at, open.orbit), (Err(SiteError::Blocked), v(3000, 3000), Some(Err(OrbitError::NoPlanet))));
    }

    #[test]
    fn the_ghost_position_is_the_one_the_sim_builds_at() {
        use sta_sim::command::Order;
        let (mut sim, db, rig) = world();
        let what = db.key("fx_orbital").unwrap();
        let cursor = v(900, 90);
        let g = ghost_site(&db, None, &sim.view(), what, rig, cursor);
        let e = Edit::Cargo(PlayerId(0), 0, Fixed::from_int(9999));
        sim.step(&[Command { player: PlayerId::BENCH, seq: 1, kind: CommandKind::Edit(e) }]);
        let o = Order::Build { builder: rig, what, at: Some(cursor) };
        sim.step(&[Command { player: PlayerId(0), seq: 2, kind: CommandKind::Order(o) }]);
        let built = sites(&mut sim, what, 1);
        // The position is exact; the heading is recomputed from the snapped point, so it may differ in the last bit.
        assert_eq!(built.len(), 1);
        assert_eq!(built[0].0, g.at);
        assert!((built[0].1.0 - g.heading.0).abs() < Fixed::from_f64(1e-6) && (built[0].1.1 - g.heading.1).abs() < Fixed::from_f64(1e-6));
        assert_eq!(ghost_site(&db, None, &sim.view(), what, rig, cursor).status, Err(SiteError::Blocked), "the planet is taken now");
    }

    /// The orbit asks for nothing but a free slot (read from the executable, static): a nebula and a station on the spot
    /// refuse neither the ghost nor the order.
    #[test]
    fn a_nebula_or_a_station_on_the_orbit_refuses_no_orbital_station() {
        let spot = v(1275, 0);
        let nebula = Region { kind: RegionKind::Nebula, odf: "synthetic_nebula".into(),
            shape: RegionShape::Sphere { centre: spot, radius: Fixed::from_int(300) } };
        for (station, regions) in [(false, vec![nebula]), (true, Vec::new())] {
            let (mut sim, db, rig) = world_with_regions(&[1000], regions.clone());
            let (what, other) = (db.key("fx_orbital").unwrap(), db.key("fx_station").unwrap());
            fund(&mut sim);
            if station {
                spawn_at(&mut sim, &db, "fx_station", spot);
            }
            assert_eq!(ghost_site_with_context(&db, None, &sim.view(), other, rig, spot, 0, &regions, &[]).status, Err(SiteError::Blocked), "an ordinary station cannot stand there");
            let g = ghost_site_with_context(&db, None, &sim.view(), what, rig, v(1100, 0), 0, &regions, &[]);
            assert_eq!((g.status, g.at), (Ok(()), spot), "station {station}");
            assert!(build(&mut sim, rig, what, v(1100, 0)), "station {station}");
            let built: Vec<_> = sites(&mut sim, what, 1).into_iter().map(|b| b.0).collect();
            assert_eq!(built, [spot], "station {station}");
        }
    }

    /// The click's order carries the raw cursor point: with two planets in reach the sim builds where the
    /// ghost showed, not where a second snap of the snapped point lands (the click used to order the snapped one).
    #[test]
    fn the_click_order_builds_where_the_ghost_is_with_two_planets() {
        use crate::ui::hud::{Armed, ghost::{build_order, site_status}, model::HudFeed};
        use sta_sim::command::Order;
        let (mut sim, db, rig) = world_with(&[1000, 1520]);
        let what = db.key("fx_orbital").unwrap();
        let cursor = v(1230, 0);
        let g = ghost_site(&db, None, &sim.view(), what, rig, cursor);
        assert_eq!((g.status, g.at), (Ok(()), v(1275, 0)));
        assert_ne!(ghost_site(&db, None, &sim.view(), what, rig, g.at).at, g.at, "a second snap moves it: the scenario");
        let feed = HudFeed { view: sim.view(), player: PlayerId(0), selected: vec![rig], content: Some(db.clone()), ..Default::default() };
        let armed = Armed { turns: 0, builder: rig, what, odf: "fx_orbital".into() };
        assert_eq!(site_status(&feed, None, &armed, cursor), (g.at, Ok(())));
        let (site_at, order) = build_order(&feed, None, &armed, cursor).unwrap();
        assert_eq!(site_at, g.at);
        assert_eq!(order, Order::Build { builder: rig, what, at: Some(cursor) });
        let e = Edit::Cargo(PlayerId(0), 0, Fixed::from_int(9999));
        sim.step(&[Command { player: PlayerId::BENCH, seq: 1, kind: CommandKind::Edit(e) }]);
        sim.step(&[Command { player: PlayerId(0), seq: 2, kind: CommandKind::Order(order) }]);
        let built: Vec<_> = sites(&mut sim, what, 1).into_iter().map(|b| b.0).collect();
        assert_eq!(built, [g.at]);
        // Open space is refused by the same call.
        assert_eq!(build_order(&feed, None, &armed, v(3000, 3000)), Err(SiteError::Blocked));
    }

    /// A second station's ghost agrees with the sim while the first one circles its planet: the first
    /// planet stays taken wherever its station is on the ring, the other planet's slot is built where
    /// the ghost showed.
    #[test]
    fn the_ghost_agrees_with_the_sim_while_a_neighbour_circles() {
        use sta_sim::command::Order;
        let (mut sim, db, rig) = world_with(&[1000, 2000]);
        let what = db.key("fx_orbital").unwrap();
        let e = Edit::Cargo(PlayerId(0), 0, Fixed::from_int(9999));
        sim.step(&[Command { player: PlayerId::BENCH, seq: 1, kind: CommandKind::Edit(e) }]);
        let first = v(900, 90);
        let order = |at, seq| Command { player: PlayerId(0), seq, kind: CommandKind::Order(Order::Build { builder: rig, what, at: Some(at) }) };
        sim.step(&[order(first, 2)]);
        let start = sites(&mut sim, what, 1)[0].0;
        // Until it is finished and has circled a good way round.
        for _ in 0..2400 {
            sim.step(&[]);
        }
        let now = sim.view().units.iter().find(|u| u.def == what).map(|u| (u.pos, u.progress)).unwrap();
        assert!(now.1.is_none() && now.0 != start, "finished and circling: {now:?}");
        let view = sim.view();
        // Its planet is taken at any cursor, the neighbour's is free and snaps where the sim builds.
        assert_eq!(ghost_site(&db, None, &view, what, rig, first).status, Err(SiteError::Blocked));
        assert_eq!(ghost_site(&db, None, &view, what, rig, now.0).status, Err(SiteError::Blocked));
        let cursor = v(2100, 60);
        let g = ghost_site(&db, None, &view, what, rig, cursor);
        assert_eq!(g.status, Ok(()));
        sim.step(&[order(cursor, 3)]);
        let built = sites(&mut sim, what, 2);
        assert!(built.iter().any(|b| b.0 == g.at), "{built:?} holds the ghost's {:?}", g.at);
    }

    #[test]
    fn an_ordinary_structure_keeps_the_site_rule() {
        let (sim, db, rig) = world();
        let what = db.key("fx_station").unwrap();
        let g = ghost_site(&db, None, &sim.view(), what, rig, v(3000, 3000));
        assert_eq!((g.status, g.at, g.orbit), (Ok(()), v(3000, 3000), None));
        // On the planet itself it is blocked, as before.
        assert_eq!(ghost_site(&db, None, &sim.view(), what, rig, v(1000, 10)).status, Err(SiteError::Blocked));
    }

    #[test]
    fn client_ghost_and_click_match_sim_for_diagonal_overlap_and_exact_touch() {
        use crate::ui::hud::{Armed, ghost::build_order, model::HudFeed};
        let (mut sim, db, rig) = world();
        let what = db.key("fx_station").unwrap();
        assert_eq!(site::footprint(&db, what), Fixed::from_f64(37.5));
        assert_eq!(site::obstacle_radius(&db, db.key("fx_world").unwrap()), Fixed::from_int(200));
        spawn_at(&mut sim, &db, "fx_station", v(3000, 3000));
        fund(&mut sim);
        let feed = HudFeed { view: sim.view(), player: PlayerId(0), selected: vec![rig], content: Some(db.clone()), ..Default::default() };
        let armed = Armed { turns: 0, builder: rig, what, odf: "fx_station".into() };
        let diagonal = v(3074, 3074);
        assert_eq!(ghost_site(&db, None, &feed.view, what, rig, diagonal).status, Err(SiteError::Blocked));
        assert_eq!(build_order(&feed, None, &armed, diagonal), Err(SiteError::Blocked));
        // Two 37.5-unit squares overlap by one unit on each axis, while their
        // centre distance exceeds the old circles' combined 75-unit radius.
        assert!(!build(&mut sim, rig, what, diagonal));
        let touching = v(3075, 3000);
        assert_eq!(ghost_site(&db, None, &feed.view, what, rig, touching).status, Ok(()));
        assert_eq!(build_order(&feed, None, &armed, touching).unwrap().1,
            Order::Build { builder: rig, what, at: Some(touching) });
        assert!(build(&mut sim, rig, what, touching), "exact edge contact is admitted by the sim");
    }

    /// The deep map depth's vertical band reaches the client: the ghost shows what the sim accepts,
    /// for a station standing high above the site and for one level with it.
    #[test]
    fn the_ghost_follows_the_match_depth_as_the_sim_does() {
        use sta_content::{MapDepth, Profile};
        let high = Vec3 { y: Fixed::from_int(1_000), ..v(3000, 3000) };
        let level = v(3000, 3000);
        let diagonal = v(3074, 3074);
        for (depth, standing, expected) in [
            (MapDepth::Normal, high, false),
            (MapDepth::Skinny, high, false),
            (MapDepth::Deep, high, true),
            (MapDepth::Deep, level, false),
        ] {
            let (mut sim, db, rig) = world_in(&[1000], Vec::new(), Profile::Sta2Classic, depth);
            let what = db.key("fx_station").unwrap();
            spawn_at(&mut sim, &db, "fx_station", standing);
            fund(&mut sim);
            let shown = ghost_site(&db, None, &sim.view(), what, rig, diagonal).status;
            assert_eq!(shown.is_ok(), expected, "{depth:?} {standing:?}: the ghost");
            assert_eq!(build(&mut sim, rig, what, diagonal), expected, "{depth:?} {standing:?}: the sim");
        }
    }

    #[test]
    fn client_context_uses_live_pending_reservations_but_not_the_armed_rigs_own() {
        let (mut sim, db, first) = world();
        let second = spawn_at(&mut sim, &db, "fx_rig", v(500, 0));
        let what = db.key("fx_station").unwrap();
        fund(&mut sim);
        let pending_at = v(3000, 3000);
        assert!(build(&mut sim, first, what, pending_at));
        let production = sim.production_view();
        let reserved = production.iter().find(|row| row.builder == first).unwrap();
        assert_eq!(reserved.site.as_ref().unwrap().entity, None);
        assert!(!reserved.jobs[0].started);
        let view = sim.view();
        assert_eq!(ghost_site_with_context(&db, None, &view, what, first, pending_at, 0, &[], &production).status, Ok(()),
            "the armed rig's own reservation is omitted");
        let encroaching = v(3074, 3074);
        assert_eq!(ghost_site_with_context(&db, None, &view, what, second, encroaching, 0, &[], &production).status,
            Err(SiteError::Blocked));
        assert!(!build(&mut sim, second, what, encroaching));
        let touching = v(3075, 3000);
        assert_eq!(ghost_site_with_context(&db, None, &view, what, second, touching, 0, &[], &production).status, Ok(()));
        assert!(build(&mut sim, second, what, touching));
    }

    /// `beneficialBuild` with its force and without: the ghost, the click and the sim agree, and the colour of a good
    /// site follows the game's hook. Invented classes.
    #[test]
    fn the_ghost_shows_and_the_sim_keeps_the_beneficial_build_rule() {
        use sta_content::{MapDepth, Profile};
        for (profile, force, shown) in [
            (Profile::Fo3, false, true), (Profile::Fo3, true, true),
            (Profile::FleetOps4, false, true), (Profile::FleetOps4, true, false),
            (Profile::Fo4, true, true), (Profile::Sta2Classic, true, false),
        ] {
            let (mut sim, db, rig) = world_of(content(profile, Some(force)), &[], Vec::new(), MapDepth::Normal);
            let what = db.key("fx_relay").unwrap();
            fund(&mut sim);
            spawn_at(&mut sim, &db, "fx_station", v(2000, 0));
            let (near, far) = (v(2200, 0), v(3000, 3000));
            let view = sim.view();
            let at = |at| ghost_site(&db, None, &view, what, rig, at);
            assert_eq!((at(near).status, at(near).beneficial), (Ok(()), shown), "{profile:?} force {force}");
            let refused = force && profile.has_fo_hook();
            assert_eq!(at(far).status, if refused { Err(SiteError::Unsuited) } else { Ok(()) }, "{profile:?} force {force}");
            assert!(!at(far).beneficial, "{profile:?} force {force}");
            assert_eq!(build(&mut sim, rig, what, far), !refused, "{profile:?} force {force}: the sim");
            assert!(build(&mut sim, rig, what, near), "{profile:?} force {force}: the sim");
        }
    }

    /// Under Roots an ally's object counts, and only one that both sides call an ally: the ghost and the sim agree.
    #[test]
    fn a_one_sided_ally_makes_no_site_good() {
        use sta_content::{MapDepth, Profile};
        use sta_sim::view::Relation;
        for (theirs, good) in [(Relation::Ally, true), (Relation::Enemy, false)] {
            let (mut sim, db, rig) = world_of(content(Profile::Fo4, Some(true)), &[], Vec::new(), MapDepth::Normal);
            fund(&mut sim);
            let station = spawn_at(&mut sim, &db, "fx_station", v(2000, 0));
            sim.units.get_mut(station).unwrap().owner = PlayerId(1);
            for (from, to, relation) in [(0, 1, Relation::Ally), (1, 0, theirs)] {
                let kind = CommandKind::Edit(Edit::SetRelation { from: PlayerId(from), to: PlayerId(to), relation });
                sim.step(&[Command { player: PlayerId::SCRIPT, seq: 0, kind }]);
            }
            let (what, at) = (db.key("fx_relay").unwrap(), v(2200, 0));
            let ghost = ghost_site(&db, None, &sim.view(), what, rig, at);
            assert_eq!(ghost.status.is_ok(), good, "{theirs:?}");
            assert_eq!(build(&mut sim, rig, what, at), good, "{theirs:?}: the sim");
        }
    }

    #[test]
    fn a_nebula_a_mission_removed_keeps_no_site_away() {
        let region = |x| Region { kind: RegionKind::Nebula, odf: "synthetic_nebula".into(),
            shape: RegionShape::Sphere { centre: v(x, 0), radius: Fixed::from_int(100) } };
        let regions = [region(0), region(500)];
        let mut view = WorldView::default();
        let standing = |view: &WorldView| standing_regions(view, &regions).map(|(index, _)| index).collect::<Vec<_>>();
        assert_eq!(standing(&view), [0, 1]);
        view.region_rows = vec![(0, sta_sim::RegionState { removed: true, drawn: v(0, 0) }), (1, sta_sim::RegionState { removed: false, drawn: v(900, 0) })];
        assert_eq!(standing(&view), [1]);
    }

    #[test]
    fn client_context_and_sim_both_reject_typed_sphere_and_box_regions() {
        let regions = vec![
            Region { kind: RegionKind::Nebula, odf: "synthetic_nebula".into(),
                shape: RegionShape::Sphere { centre: v(4000, 4000), radius: Fixed::from_int(100) } },
            Region { kind: RegionKind::AsteroidField, odf: "synthetic_field".into(),
                shape: RegionShape::Box { min: v(4900, 4950), max: v(5100, 5050) } },
        ];
        let (mut sim, db, rig) = world_with_regions(&[1000], regions.clone());
        let what = db.key("fx_station").unwrap();
        fund(&mut sim);
        for at in [v(4100, 4000), v(5110, 5000)] {
            assert_eq!(ghost_site_with_context(&db, None, &sim.view(), what, rig, at, 0, &regions, &[]).status,
                Err(SiteError::Blocked));
            assert!(!build(&mut sim, rig, what, at));
        }
    }
}
