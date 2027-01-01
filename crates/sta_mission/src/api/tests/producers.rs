//! The producer, shipyard and research station names of MMM's loader (#2028 batch R2), as the
//! Roots loader (`mmm_loader.dll`, read from its source and binary, static) gives them. Made-up
//! names; the producer rows are written into the view by hand (the sim side is tested in
//! `sta_sim::production::script`).

use sta_content::{ContentDb, DefRef, MapDef, Profile, UnitDef};
use sta_sim::command::{BuildQueueEdit, Target};
use sta_sim::view::ProducerRow;

use super::*;

struct Scene {
    rt: MissionRuntime,
    view: WorldView,
    /// yard, rig, site, lab, pod, boat
    ids: [EntityId; 6],
}

fn unit(name: &str, class: &str) -> UnitDef {
    let mut d = UnitDef::new(name, class);
    d.hull = Fixed::from_int(100);
    d
}

fn scene() -> Scene {
    let mut yard = unit("p_yard", "shipyard");
    yard.build.list = vec![DefRef::new("p_boat")];
    let db = Arc::new(
        ContentDb::builder()
            .profile(Profile::Fo4)
            .unit(yard)
            .unit(unit("p_rig", "constructionrig"))
            .unit(unit("p_site", "starbase"))
            .unit(unit("p_lab", "research"))
            .unit(unit("p_pod", "pod"))
            .unit(unit("p_boat", "craft"))
            .build()
            .unwrap(),
    );
    let seat = |n| PlayerSetup { id: PlayerId(n), team: TeamId(n), race: "fx".into(), control: Control::Idle };
    let setup = GameSetup { seed: 3, map: Arc::new(MapDef::empty()), content: db.clone(), players: vec![seat(0)], options: GameOptions::default() };
    let mut sim = Sim::from_setup(&setup);
    let ids = ["p_yard", "p_rig", "p_site", "p_lab", "p_pod", "p_boat"].map(|odf| {
        let at = Vec3::from_f32([db.key(odf).unwrap().0 as f32 * 500.0, 0.0, 0.0]);
        sim.spawn_def(db.key(odf).unwrap(), PlayerId(0), at, (Fixed::ONE, Fixed::ZERO)).unwrap()
    });
    let [yard, rig, site, lab, pod, boat_id] = ids;
    let boat = db.key("p_boat").unwrap();
    let mut view = (*sim.view()).clone();
    view.producer_rows = vec![
        ProducerRow { id: yard, queue: vec![boat, boat], building: Some([30, 120]), rally: Some(v(10, 20)), default_rally: Some(v(70, 80)), last_built: Some(boat_id), ..ProducerRow::default() },
        ProducerRow { id: rig, building: Some([5, 10]), welding: Some(site), ..ProducerRow::default() },
        ProducerRow { id: site, default_rally: Some(v(30, 40)), time_left: 45, ..ProducerRow::default() },
        ProducerRow { id: lab, pods: vec![pod], ..ProducerRow::default() },
    ];
    let cfg = MissionConfig { content: Some(db), view: Some(view.clone()), ..MissionConfig::default() };
    let rt = MissionRuntime::from_source_with(
        "missions/T.lua",
        "function U(odf) return EntityFinder(function(e) return e.odf == odf .. '.odf' end):findOne() end",
        1,
        cfg,
    );
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    Scene { rt, view, ids }
}

fn seconds(ticks: u64) -> f64 {
    ticks as f64 / f64::from(sta_core::TICK_HZ)
}

#[test]
fn a_yard_reads_its_queue_timer_and_rally_point() {
    let s = scene();
    let read: (bool, i64, String, f64, f64, f64, f64) = s.rt.eval(
        "local q = U('p_yard').buildQueue
         return q.empty, #q.items, q.items[1].odf, q.timeRemaining, U('p_yard').buildObjectTime, U('p_yard').rallyPoint.x, U('p_yard').rallyPoint.z",
    ).unwrap();
    assert_eq!(read, (false, 2, "p_boat.odf".into(), seconds(90), seconds(120), 10.0, 20.0));
    let idle: (bool, f64, f64) =
        s.rt.eval("local l = U('p_lab'); return l.buildQueue.empty, l.buildQueue.timeRemaining, l.buildObjectTime").unwrap();
    assert_eq!(idle, (true, 0.0, 0.0), "nothing building");
    let unset: (f64, f64, f64, f64) = s.rt.eval(
        "local b = U('p_site'); return b.rallyPoint.x, b.rallyPoint.z, b.buildQueue.timeRemaining, b.buildObjectTime",
    ).unwrap();
    assert_eq!(unset, (30.0, 40.0, seconds(45), 0.0), "no rally set reads the default; a stopped build leaves its time");
    assert!(s.rt.unsupported().is_empty(), "{:?}", s.rt.unsupported());
}

#[test]
fn last_built_is_the_unit_the_producer_last_finished() {
    let s = scene();
    let [.., boat] = s.ids;
    // The script saw no build: the simulation remembers those from before it.
    assert_eq!(s.rt.eval::<u32>("return U('p_yard').lastBuilt.id").unwrap(), boat.0);
    assert!(s.rt.eval::<bool>("return U('p_lab').lastBuilt == nil").unwrap(), "nil before any build");
}

#[test]
fn a_weld_links_the_rig_the_site_and_the_class_being_built() {
    let s = scene();
    let [_, rig, site, ..] = s.ids;
    let read: (u32, u32, String, f64) = s.rt.eval(
        "return U('p_rig').constructionObject.id, U('p_site').builder.id, U('p_site').buildClass.odf, U('p_rig').buildQueue.timeRemaining",
    ).unwrap();
    assert_eq!(read, (site.0, rig.0, "p_site.odf".into(), seconds(5)));
    assert!(s.rt.unsupported().is_empty(), "{:?}", s.rt.unsupported());
    s.rt.eval::<()>("local _ = U('p_yard').builder; local _ = U('p_boat').constructionObject").unwrap();
    let counted = s.rt.unsupported();
    assert!(counted.iter().any(|(k, _)| k.contains("builder")) && counted.iter().any(|(k, _)| k.contains("constructionObject")), "names those classes do not have: {counted:?}");
}

#[test]
fn a_research_station_lists_its_pods_and_a_pod_names_its_station() {
    let s = scene();
    let [.., lab, pod, _] = s.ids;
    let read: (i64, u32, u32) = s.rt.eval("local p = U('p_lab').pods; return #p, p[1].id, U('p_pod').station.id").unwrap();
    assert_eq!(read, (1, pod.0, lab.0));
}

#[test]
fn build_queue_methods_and_rally_writes_become_script_commands() {
    let mut s = scene();
    let [yard, ..] = s.ids;
    let pushed: (bool, bool) = s.rt.eval(
        "local q = U('p_yard').buildQueue
         local a, b = q:push('p_boat.odf'), q:push('p_none.odf')
         q:pop(); q:clear(); q:complete(); q:remove(2); q:remove(0)
         U('p_yard').rallyPoint = Vector(1, 0, 2)
         return a, b",
    ).unwrap();
    assert_eq!(pushed, (true, false), "an ODF that names no unit answers false");
    let edits: Vec<_> = s.rt.take_commands().into_iter().map(|c| (c.player, c.kind)).collect();
    let key = sta_content::ContentKey(edits.iter().find_map(|(_, k)| match k {
        CommandKind::Edit(Edit::BuildQueue(_, BuildQueueEdit::Push(key))) => Some(key.0),
        _ => None,
    }).unwrap());
    let q = |e| (PlayerId::SCRIPT, CommandKind::Edit(Edit::BuildQueue(yard, e)));
    assert_eq!(edits, vec![
        q(BuildQueueEdit::Push(key)),
        q(BuildQueueEdit::Pop),
        q(BuildQueueEdit::Clear),
        q(BuildQueueEdit::Complete),
        q(BuildQueueEdit::Remove(1)),
        (PlayerId::SCRIPT, CommandKind::Order(Order::Rally { builders: vec![yard], at: Target::Point(v(1, 2)) })),
    ], "remove(0) has no entry: nothing");
}

#[test]
fn a_rally_point_on_a_class_without_one_is_stored_on_the_handle() {
    let mut s = scene();
    let read: f64 = s.rt.eval("local b = U('p_boat'); b.rallyPoint = 7; return b.rallyPoint").unwrap();
    assert_eq!(read, 7.0);
    assert!(s.rt.take_commands().is_empty());
}

/// The original drops the running build from the list at once; STA64 lists it until it is
/// finished, on purpose (docs/DIFFERENCES.md).
#[test]
fn items_still_lists_the_running_build_after_a_clear() {
    let mut s = scene();
    s.rt.eval::<()>("U('p_yard').buildQueue:clear()").unwrap();
    assert_eq!(s.rt.take_commands().len(), 1);
    // What the simulation leaves of it: the build in progress.
    let mut view = s.view.clone();
    let row = view.producer_rows.iter_mut().find(|r| r.id == s.ids[0]).unwrap();
    row.queue.truncate(1);
    s.rt.think(&view, &[], &mut Vec::new());
    let read: (i64, String, f64) = s.rt.eval("local q = U('p_yard').buildQueue; return #q.items, q.items[1].odf, q.timeRemaining").unwrap();
    assert_eq!(read, (1, "p_boat.odf".into(), seconds(90)));
}
