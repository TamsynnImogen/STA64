//! The stuck-order watch rows' load validation, at the bytes level.

use super::*;

fn world() -> (Sim, EntityId, Arc<ContentDb>) {
    let mut sim = crate::movement::approach_tests::sim(crate::movement::approach_tests::db(sta_content::Profile::Sta2Classic, Some(1100)));
    let db = Arc::clone(sim.content.as_ref().unwrap());
    let id = sim.spawn_def(db.key("st_destroy").unwrap(), PlayerId(1), Vec3::ZERO, (Fixed::ZERO, Fixed::ONE)).unwrap();
    (sim, id, db)
}

fn row() -> crate::watchdog::Row {
    crate::watchdog::Row { target: Vec3::ZERO, best: 0, since: 0, reported: false, keep_out: Vec3::ZERO, replanned: 0, keep_out_radius: Fixed::ZERO, born: 0, replans: 0, own_keep_out: Vec3::ZERO, headway: false, look: Default::default() }
}

#[test]
fn malformed_watch_records_are_rejected_for_the_right_reason() {
    let (sim, id, db) = world();
    let bytes = sim.snapshot();
    let load = |rec: Vec<u8>| chain::corrupt(&chain::with(&bytes, chain::WATCH, rec), Some(db.clone()));
    let ok = chain::with(&bytes, chain::WATCH, chain::enc(&WatchRec { version: 1, rows: vec![(id, row())] }));
    assert!(Sim::from_snapshot(&ok, Some(db.clone())).is_ok());
    assert_eq!(load(chain::enc(&WatchRec { version: 1, rows: vec![(id, row()), (id, row())] })), "order watch rows out of order");
    assert_eq!(load(chain::enc(&WatchRec { version: 1, rows: vec![(EntityId(999), row())] })), "order watch entity is not a craft");
    let future = crate::watchdog::Row { since: u64::MAX, ..row() };
    assert_eq!(load(chain::enc(&WatchRec { version: 1, rows: vec![(id, future)] })), "order watch row from the future");
    let asked = crate::watchdog::Look { asked: u64::MAX, ..Default::default() };
    assert_eq!(load(chain::enc(&WatchRec { version: 1, rows: vec![(id, crate::watchdog::Row { look: asked, ..row() })] })), "order watch row from the future");
    assert_eq!(load(chain::enc(&WatchRec { version: 2, rows: Vec::new() })), "unknown order watch record version");
    let trailing = chain::trailing(&bytes, &[0]);
    assert_eq!(chain::corrupt(&trailing, Some(db.clone())), "trailing bytes");
}

/// The record of builds and trade visits that are over is checked on load: a row of a unit that is gone, a stopped
/// build with no time left and rows out of order are refused.
#[test]
fn malformed_records_of_what_is_over_are_rejected() {
    let (sim, id, db) = world();
    let bytes = sim.snapshot();
    let with = |rec: OverRec| chain::with(&bytes, chain::OVER, chain::enc(&rec));
    let gone = EntityId(999);
    let ok = with(((vec![(id, id)], vec![(id, 3)]), vec![(id, id)]));
    assert!(Sim::from_snapshot(&ok, Some(db.clone())).is_ok());
    let builds: [crate::production::memory::MemoryRec; 4] = [
        (vec![(gone, id)], vec![]),
        (vec![(id, gone)], vec![]),
        (vec![(id, id), (id, id)], vec![]),
        (vec![], vec![(id, 0)]),
    ];
    for rec in builds {
        let why = chain::corrupt(&with((rec.clone(), vec![])), Some(db.clone()));
        assert!(why.contains("producers' last builds"), "{rec:?}: {why}");
    }
    for visits in [vec![(gone, id)], vec![(id, gone)], vec![(id, id), (id, id)]] {
        let why = chain::corrupt(&with((Default::default(), visits.clone())), Some(db.clone()));
        assert!(why.contains("trade visits that ended"), "{visits:?}: {why}");
    }
}
