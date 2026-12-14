//! Exercise a paid research order through the same journal and container as a match.
use super::*;
use sta_content::{DefRef, Profile, RepairAttachment, ResearchSlot, TechTree, UnitDef};

fn laboratory() -> Arc<ContentDb> {
    let mut lab = UnitDef::new("lab", "research");
    lab.hull = Fixed::from_int(100);
    lab.build.list.push(DefRef::new("permit"));
    lab.research_slots.push(ResearchSlot {
        node: "socket".into(),
        reserved_for: None,
        pose: Some(RepairAttachment {
            origin: v(10, 0),
            axes: [
                v(1, 0),
                Vec3 {
                    x: Fixed::ZERO,
                    y: Fixed::ONE,
                    z: Fixed::ZERO,
                },
                v(0, 1),
            ],
        }),
    });
    let mut permit = UnitDef::new("permit", "pod");
    permit.hull = Fixed::from_int(20);
    permit.build.cost = vec![Fixed::from_int(37)];
    permit.build.ticks = 10;
    let mut yard = UnitDef::new("yard", "shipyard");
    yard.hull = Fixed::from_int(100);
    yard.build.list.push(DefRef::new("courier"));
    let mut courier = UnitDef::new("courier", "craft");
    courier.hull = Fixed::from_int(60);
    courier.build.ticks = 3;
    let (tree, warnings) = TechTree::parse(
        "lab.tt",
        "lab.odf 0\nyard.odf 0\npermit.odf 1 lab.odf\ncourier.odf 1 permit.odf\n",
    );
    assert!(warnings.is_empty(), "{warnings:?}");
    Arc::new(
        ContentDb::builder()
            .profile(Profile::Sta2Classic)
            .unit(lab)
            .unit(permit)
            .unit(yard)
            .unit(courier)
            .tech_tree(tree)
            .build()
            .unwrap(),
    )
}

#[test]
fn purchased_research_unlocks_production_across_save_and_replay() {
    let db = laboratory();
    let key = |name| db.key(name).unwrap();
    let build = |builder, name| Order::Build {
        builder,
        what: key(name),
        at: None,
    };
    let scenario = make(
        "paid research",
        laboratory,
        Control::Human,
        &[("lab", P0, -200, 0), ("yard", P0, 200, 0)],
        35,
        |ids, script| {
            script.edit(1, Edit::Cargo(P0, 0, Fixed::from_int(100)));
            script.order(2, P0, build(ids[1], "courier"));
            script.order(4, P0, build(ids[0], "permit"));
            script.order(7, P0, build(ids[1], "courier"));
            script.order(20, P0, build(ids[1], "courier"));
        },
    );
    // In flight, under construction and complete, before ordering the dependent ship.
    let r = check(scenario, &[4, 8, 19]);
    let balance = |t: usize| r.outs[t].view.player(P0).unwrap().resources[0];
    let owned = |t: usize, name| {
        r.outs[t]
            .view
            .units
            .iter()
            .filter(|u| u.owner == P0 && u.def == key(name))
            .count()
    };
    assert_eq!(owned(3, "lab"), 1);
    assert_eq!(balance(3), Fixed::from_int(100));
    let rejected: Vec<_> = r
        .outs
        .iter()
        .enumerate()
        .filter(|(_, out)| {
            out.events
                .iter()
                .any(|e| matches!(e, SimEvent::Rejected { .. }))
        })
        .map(|(i, _)| i)
        .collect();
    assert_eq!(rejected, [2, 7]);
    assert_eq!(owned(7, "permit"), 0);
    assert_eq!(owned(18, "permit"), 1);
    assert_eq!(owned(18, "courier"), 0);
    assert_eq!(owned(34, "courier"), 1);
    for tick in 5..35 {
        assert_eq!(balance(tick), Fixed::from_int(63), "tick {tick}");
    }
    let replay = Replay::decode(&r.last_replay).unwrap();
    let finished = replay.play(db).unwrap();
    assert!(finished.snapshot() == r.last_snapshot);
}
