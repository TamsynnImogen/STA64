//! Handles of the map's nebulae (#2028 S1): the Roots loader's finder walks every live object, a
//! map's nebulae included, and gives each a `Nebula` handle (read from the loader source, static).
//! STA64 names them by the map region handle numbers. Made-up names and values.

use sta_content::{ContentDb, MapDef, NebulaPathing, Profile, Region, RegionKind, RegionLabel, RegionShape, UnitDef};
use sta_sim::command::{Command, RegionEdit};
use sta_sim::present::{map_region_handle, Presentation};

use super::*;

fn unit(name: &str, class: &str) -> UnitDef {
    let mut d = UnitDef::new(name, class);
    d.hull = Fixed::from_int(100);
    d.radius = Fixed::from_int(10);
    d
}

fn sphere(x: i32, z: i32) -> RegionShape {
    RegionShape::Sphere { centre: Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::from_int(z) }, radius: Fixed::from_int(200) }
}

/// A map with an asteroid field (region 0), a labelled nebula (1) and an unlabelled one (2), and a
/// sim with one craft of seat 0.
fn world() -> (Sim, Arc<ContentDb>, Arc<MapDef>) {
    let mut haze = unit("m_haze", "nebula_obj");
    haze.nebula_pathing = Some(NebulaPathing { cost: None, planned: true, build_inside: true, cost_authoritative: false });
    let db = Arc::new(ContentDb::builder().profile(Profile::Fo4).unit(unit("m_skiff", "craft")).unit(haze).unit(unit("m_rocks", "asteroidfield")).build().unwrap());
    let mut map = MapDef::empty();
    map.regions = vec![
        Region { kind: RegionKind::AsteroidField, odf: "m_rocks".into(), shape: sphere(-3000, 0) },
        Region { kind: RegionKind::Nebula, odf: "m_haze".into(), shape: sphere(1000, 2000) },
        Region { kind: RegionKind::Nebula, odf: "m_haze".into(), shape: sphere(4000, -500) },
    ];
    map.region_labels = vec![RegionLabel { region: 1, label: "Veil".into() }];
    let map = Arc::new(map);
    let seat = PlayerSetup { id: PlayerId(0), team: TeamId(0), race: "zeta".into(), control: Control::Idle };
    let setup = GameSetup { seed: 3, map: map.clone(), content: db.clone(), players: vec![seat], options: GameOptions::default() };
    let mut sim = Sim::from_setup(&setup);
    sim.spawn_def(db.key("m_skiff").unwrap(), PlayerId(0), Vec3::ZERO, (Fixed::ONE, Fixed::ZERO)).unwrap();
    (sim, db, map)
}

fn runtime(sim: &Sim, db: &Arc<ContentDb>, map: &MapDef) -> MissionRuntime {
    let cfg = MissionConfig {
        content: Some(db.clone()),
        view: Some((*sim.view()).clone()),
        regions: map.regions.clone(),
        region_labels: map.region_labels.clone(),
        ..MissionConfig::default()
    };
    let rt = MissionRuntime::from_source_with("missions/T.lua", "", 1, cfg);
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    rt
}

fn region_edit(sim: &mut Sim, e: RegionEdit) {
    let out = sim.step(&[Command { player: PlayerId::SCRIPT, seq: 0, kind: CommandKind::Edit(Edit::Region(e)) }]);
    assert!(!out.events.iter().any(|ev| matches!(ev, SimEvent::Rejected { .. })), "{e:?}");
}

#[test]
fn the_finder_returns_the_maps_nebulae_after_the_units() {
    let (sim, db, map) = world();
    let rt = runtime(&sim, &db, &map);
    let found: (i64, String, String, String) = rt
        .eval("local all = EntityFinder():find(); local n = all[2]; return #all, all[1].odf, n.odf, tostring(n.label)")
        .unwrap();
    assert_eq!(found, (3, "m_skiff.odf".into(), "m_haze.odf".into(), "Veil".into()), "the craft, then both nebulae; no asteroid field");
    let ids: (i64, i64) = rt.eval("local all = EntityFinder():find(); return all[2].id, all[3].id").unwrap();
    assert_eq!(ids, (i64::from(map_region_handle(1).unwrap().0), i64::from(map_region_handle(2).unwrap().0)));
    let filtered: (i64, i64, i64) = rt
        .eval("return #EntityFinder():find({player = 0}), #EntityFinder():find({type = Entity.Type.Nebula}), #EntityFinder():find('Veil')")
        .unwrap();
    assert_eq!(filtered, (1, 2, 1), "a nebula belongs to no seat; type and label filters see it");
    // A predicate reading the owner's number first, as broad stock finders do, sees the neutral team
    // and leaves the nebulae out (a nil owner would raise, and a raising filter counts as passed).
    let by_seat: i64 = rt.eval("return #EntityFinder(function(e) return e:isType(Entity.Type.GameObject) and e.player.number == 0 end):find()").unwrap();
    assert_eq!(by_seat, 1);
    // A finder for the neutral team's objects lists the map's nebulae (and the neutral units).
    let neutral: i64 = rt.eval(&format!("return #EntityFinder():find({{player = {}}})", sta_sim::world::NEUTRAL.0)).unwrap();
    assert_eq!(neutral, 2);
    assert!(rt.unsupported().is_empty(), "{:?}", rt.unsupported());
}

#[test]
fn a_map_nebula_is_a_nebula_where_the_map_placed_it() {
    let (sim, db, map) = world();
    let rt = runtime(&sim, &db, &map);
    rt.eval::<()>("n = EntityFinder():find({label = 'Veil'})[1]").unwrap();
    let types: (bool, bool, bool, bool, bool) = rt
        .eval("local T = Entity.Type; return n:isType(T.Nebula), n:isType(T.AreaEffectObject), n:isType(T.TerrainObject), n:isType(T.Entity), n:isType(T.Craft)")
        .unwrap();
    assert_eq!(types, (true, true, true, true, false));
    let at: (f64, f64, f64, bool, bool) = rt.eval("local p = n.position; return p.x, p.y, p.z, n.valid, n.destroyed").unwrap();
    assert_eq!(at, (1000.0, 0.0, 2000.0, true, false));
    assert!(rt.eval::<bool>("return n.allowConstruction").unwrap(), "the class's canWeBuildInHere");
    rt.eval::<()>("n.allowConstruction = false").unwrap();
    assert!(!rt.eval::<bool>("return EntityFinder():find({label = 'Veil'})[1].allowConstruction").unwrap(), "read back on every handle");
    let own: (String, String, f64, f64, f64) = rt.eval("return n.class.label, n.class.odf, n.hull, n.hullValue, n.maxHull").unwrap();
    assert_eq!(own, ("nebula_obj".into(), "m_haze.odf".into(), 1.0, 100.0, 100.0));
    assert!(!rt.unsupported().iter().any(|(k, _)| k.contains("allowConstruction")), "{:?}", rt.unsupported());
}

/// `remove()` on a map nebula takes the region away, at once for the script and in the next step for everyone.
#[test]
fn removing_a_map_nebula_ends_its_region() {
    let (mut sim, db, map) = world();
    let mut rt = runtime(&sim, &db, &map);
    let read: (bool, bool, i64) = rt
        .eval("n = EntityFinder():find({label = 'Veil'})[1]; n:remove(); return n.valid, n.destroyed, #EntityFinder():find({type = Entity.Type.Nebula})")
        .unwrap();
    assert_eq!(read, (false, true, 1));
    let out = sim.step(&rt.take_commands());
    assert!(!out.events.iter().any(|e| matches!(e, SimEvent::Rejected { .. })));
    assert!(out.view.region_rows.iter().any(|(region, row)| *region == 1 && row.removed));
}

/// What STA64 answers for sight and relations on a map nebula. The original reads the nebula object's
/// per-team visibility bits and its team's relation; neither is settled for a map nebula (a `[?]` in
/// `docs/todo/mission-roots-small-rows.md`): STA64 answers "not seen" and the neutral team's relation.
#[test]
fn sight_and_relations_of_a_map_nebula() {
    let (sim, db, map) = world();
    let rt = runtime(&sim, &db, &map);
    rt.eval::<()>("n = EntityFinder():find({label = 'Veil'})[1]; craft = EntityFinder():find()[1]").unwrap();
    let read: (bool, String, String) = rt.eval("return n:canPlayerSee(craft.player), n.player:getRelation(craft.player), craft.player:getRelation(n.player)").unwrap();
    assert_eq!(read, (false, "Neutral".into(), "Neutral".into()));
}

#[test]
fn a_map_nebula_handle_follows_the_sims_saved_region_state() {
    let (mut sim, db, map) = world();
    region_edit(&mut sim, RegionEdit::Move(1, Vec3::from_f32([1500.0, 0.0, 2500.0])));
    region_edit(&mut sim, RegionEdit::Remove(2));
    let restored = Sim::from_snapshot(&sim.snapshot(), Some(db.clone())).unwrap();
    let rt = runtime(&restored, &db, &map);
    rt.eval::<()>("moved = EntityFinder():find({label = 'Veil'})[1]").unwrap();
    let read: (i64, f64, f64, bool) = rt.eval("return #EntityFinder():find(), moved.position.x, moved.position.z, moved.valid").unwrap();
    assert_eq!(read, (2, 1500.0, 2500.0, true), "the moved nebula is drawn at its new place; the removed one is gone");
    assert_eq!(rt.eval::<i64>("return moved.id").unwrap(), i64::from(map_region_handle(1).unwrap().0));
}

#[test]
fn spin_weights_on_a_map_nebula_reach_the_presentation_queue() {
    let (sim, db, map) = world();
    let mut rt = runtime(&sim, &db, &map);
    let read: (f64, f64) = rt
        .eval("local n = EntityFinder():find({label = 'Veil'})[1]; n.deltaYaw = 2; n.deltaRoll = 0.5; local m = EntityFinder():find({label = 'Veil'})[1]; return m.deltaYaw, m.deltaPitch")
        .unwrap();
    assert_eq!(read, (2.0, 0.0), "every handle of the nebula reads the weights");
    let nebula = map_region_handle(1).unwrap();
    let spins: Vec<_> = rt
        .take_commands()
        .into_iter()
        .filter_map(|c| match c.kind {
            CommandKind::Edit(Edit::Present(Presentation::NebulaSpin { nebula: n, axes })) => Some((n, axes)),
            _ => None,
        })
        .collect();
    let (half, two) = (Fixed::from_f64(0.5), Fixed::from_int(2));
    assert_eq!(spins, [(nebula, [Fixed::ZERO, Fixed::ZERO, two]), (nebula, [half, Fixed::ZERO, two])]);
}
