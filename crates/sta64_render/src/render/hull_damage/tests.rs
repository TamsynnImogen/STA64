//! Hull damage without a renderer: a made-up box of a ship, views and hits handed in, marks and slots read back.

use super::*;
use sta_assets::model::{Group, Maps, Mesh as SourceMesh, Node, NodeKind, SourceFormat};
use sta_content::UnitDef;
use sta_core::{ContentKey, Fixed, PlayerId};
use sta_sim::command::{Command, LocalRouter};
use sta_sim::source::WorldSource;
use sta_sim::view::{TickOutput, WorldView};

/// Half the box's length, and half its width and height.
const LONG: f32 = 40.0;
const SLIM: f32 = 10.0;

struct Views(Arc<WorldView>);
impl WorldSource for Views {
    sta_sim::stateless_source!();
    fn step(&mut self, _: &[Command]) -> TickOutput {
        TickOutput { view: self.0.clone(), events: Vec::new() }
    }
    fn view(&self) -> Arc<WorldView> {
        self.0.clone()
    }
}

/// A closed box, its faces outward in the drawn space (the file's z is the other way round).
fn model() -> Arc<Model> {
    let corner = |i: usize| [if i & 1 == 0 { -SLIM } else { SLIM }, if i & 2 == 0 { -SLIM } else { SLIM }, if i & 4 == 0 { LONG } else { -LONG }];
    let mut faces = Vec::new();
    for [a, b, c, d] in [[0u32, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]] {
        faces.extend([[(a, 0), (b, 0), (c, 0)], [(a, 0), (c, 0), (d, 0)]]);
    }
    let mesh = SourceMesh {
        positions: (0..8).map(corner).collect(),
        uvs: vec![[0.0, 0.0]],
        groups: vec![Group { material: "plain".into(), blend: "default".into(), maps: Maps::default(), faces }],
        two_sided: false,
        flags: 0,
    };
    Arc::new(Model {
        format: SourceFormat::Sod,
        version: 1.9,
        materials: Vec::new(),
        nodes: vec![Node { name: "hull".into(), parent: None, children: vec![], transform: sta_assets::a2fmt::Matrix34::IDENTITY, kind: NodeKind::Mesh(mesh) }],
        channels: Vec::new(),
        flipbooks: Vec::new(),
        warnings: Vec::new(),
        pbr: None,
    })
}

struct Bench {
    app: App,
    db: Arc<ContentDb>,
    hull: [f32; 2],
    progress: Option<f32>,
}

const SHIP: EntityId = EntityId(7);
const ENEMY: EntityId = EntityId(8);

impl Bench {
    /// A ship with `hull` of 100 points left and a shooter off its left side, the option `on`.
    fn new(hull: f32, on: bool) -> Bench {
        Bench::with(hull, on, |_| {}, None)
    }

    fn with(hull: f32, on: bool, change: impl FnOnce(&mut UnitDef), progress: Option<f32>) -> Bench {
        let mut def = UnitDef::new("made_up", "craft");
        def.race = "grown_ones".into();
        change(&mut def);
        let db = Arc::new(ContentDb::builder().unit(def).build().unwrap());
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, TransformPlugin))
            .add_message::<SimMsg>()
            .init_resource::<SimEntities>()
            .init_resource::<DamageState>()
            .insert_resource(HullDamage(on))
            .insert_resource(ContentRes(db.clone()))
            .insert_resource(SimLink::new(Box::new(Views(Arc::new(WorldView::default()))), Box::new(LocalRouter::new()), PlayerId(0)))
            .add_systems(Update, (hits, mark).chain())
            .add_systems(PostUpdate, write);
        let mut bench = Bench { app, db, hull: [hull, 100.0], progress };
        bench.spawn();
        let enemy = bench.app.world_mut().spawn((Transform::from_xyz(-400.0, 0.0, 0.0), Visibility::default())).id();
        bench.app.world_mut().resource_mut::<SimEntities>().0.insert(ENEMY, enemy);
        bench.frames(4);
        bench
    }

    fn key(&self) -> ContentKey {
        self.db.key("made_up").unwrap()
    }

    fn spawn(&mut self) -> Entity {
        let (db, key) = (self.db.clone(), self.key());
        let world = self.app.world_mut();
        let root = world.spawn((SimEntity(SHIP), ModelInstance::new(key, model(), 1.0, db.unit(key).unwrap()), Transform::from_xyz(0.0, 0.0, 30.0), Visibility::default())).id();
        let node = world.spawn((ModelNode { root, index: 0 }, Name::new("hull"), Transform::IDENTITY, Visibility::Inherited, ChildOf(root))).id();
        world.spawn((ModelPart { node: 0, group: 0, base: Handle::default() }, HullPart::default(), Transform::IDENTITY, ChildOf(node)));
        world.resource_mut::<SimEntities>().0.insert(SHIP, root);
        root
    }

    fn ship(&self) -> Entity {
        self.app.world().resource::<SimEntities>().0[&SHIP]
    }

    fn part(&mut self) -> Entity {
        self.app.world_mut().query_filtered::<Entity, With<HullPart>>().single(self.app.world()).unwrap()
    }

    fn frames(&mut self, n: usize) {
        for _ in 0..n {
            let mut view = WorldView::default();
            view.units.push(UnitView {
                id: SHIP, def: self.key(), owner: PlayerId(0), pos: sta_core::Vec3::ZERO, heading: (Fixed::ZERO, Fixed::ONE), speed: Fixed::ZERO,
                hull: self.hull.map(|h| Fixed::from_f64(h.into())), shields: [[Fixed::ZERO; 2]; 4], flags: UnitFlags::default(),
                progress: self.progress.map(|p| Fixed::from_f64(p.into())), crew: None, energy: None, autonomy: None,
            });
            self.app.world_mut().resource_mut::<SimLink>().feed(Arc::new(view));
            self.app.update();
        }
    }

    /// A hit that takes `hull` points (and `shield` from the shields).
    fn hit(&mut self, hull: f32, shield: f32) {
        self.hull[0] -= hull;
        self.app.world_mut().write_message(SimMsg(SimEvent::Hit {
            target: SHIP, by: ENEMY, weapon: ContentKey::NONE, facing: 0, shield: Fixed::from_f64(shield.into()), hull: Fixed::from_f64(hull.into()),
            at: sta_core::Vec3::from_f32([0.0, 0.0, -30.0]),
        }));
        self.frames(1);
    }

    fn marks(&self) -> &[Mark] {
        self.app.world().get::<HullMarks>(self.ship()).map_or(&[], |m| &m.marks)
    }

    fn places(&self) -> Vec<Vec3> {
        self.marks().iter().map(|m| m.on[0].at).collect()
    }

    fn left(&self) -> f32 {
        self.marks().iter().map(|m| m.left).sum()
    }

    fn tag(&mut self) -> Option<u32> {
        let part = self.part();
        self.app.world().get::<MeshTag>(part).map(|t| t.value)
    }

    fn set(&mut self, on: bool) {
        self.app.insert_resource(HullDamage(on));
        self.frames(1);
    }
}

#[test]
fn a_hull_hit_marks_the_side_it_came_from() {
    let mut b = Bench::new(100.0, true);
    assert!(b.marks().is_empty() && b.tag().is_none(), "an undamaged ship carries nothing");
    b.hit(8.0, 0.0);
    assert_eq!(b.marks().len(), 1);
    let (at, normal) = (b.marks()[0].on[0].at, b.marks()[0].on[0].normal);
    assert!((at.x + SLIM).abs() < 0.01 && normal.x < -0.99, "on the left side, out of the hull: {at} {normal}");
    assert!(b.marks()[0].heat == 1.0 && b.marks()[0].open > 0.0);
    assert!(b.tag().is_some_and(is_mark_tag));
}

#[test]
fn a_hit_on_the_shields_alone_leaves_no_mark() {
    let mut b = Bench::new(100.0, true);
    b.hit(0.0, 30.0);
    b.frames(3);
    assert!(b.marks().is_empty() && b.tag().is_none());
}

#[test]
fn a_light_hit_burns_and_a_heavy_one_opens_the_hull_wider() {
    let of = |hull: f32| {
        let mut b = Bench::new(100.0, true);
        b.hit(hull, 0.0);
        (b.marks()[0].radius, b.marks()[0].open)
    };
    let (light, heavy) = (of(1.0), of(12.0));
    assert_eq!(light.1, 0.0);
    assert!(heavy.0 > light.0 && heavy.1 > 0.9, "{light:?} {heavy:?}");
}

/// Armada I's single pool: the upper half stands for the shields.
#[test]
fn a_single_pool_marks_the_hull_from_its_lower_half_on() {
    let mut b = Bench::with(100.0, true, |def| def.features.get_or_insert_default().a1_compat = true, None);
    b.hit(30.0, 0.0);
    assert!(b.marks().is_empty(), "70 of 100: still the shields");
    b.hit(30.0, 0.0);
    assert_eq!(b.marks().len(), 1, "40 of 100: the hull");
    assert!((b.left() - 0.2).abs() < 0.01, "a fifth of the hull's half is gone: {}", b.left());
}

#[test]
fn repair_fades_the_oldest_first_and_a_whole_hull_is_clean() {
    let mut b = Bench::new(100.0, true);
    for _ in 0..5 {
        b.hit(9.0, 0.0);
    }
    let before: Vec<f32> = b.marks().iter().map(|m| m.seed).collect();
    assert!(before.len() >= 2, "hits scatter");
    b.hull[0] = 80.0;
    b.frames(1);
    assert!((b.left() - 0.2).abs() < 0.01, "{}", b.left());
    assert_eq!(b.marks().last().unwrap().seed, *before.last().unwrap(), "the newest stays");
    b.hull[0] = 100.0;
    b.frames(1);
    assert!(b.marks().is_empty());
    b.frames(1);
    assert!(b.tag().is_none(), "and the part draws as if nothing had been");
    assert_eq!(b.app.world().resource::<DamageState>().free.len(), 1, "its slot is free again");
}

#[test]
fn a_unit_first_seen_damaged_has_the_same_cold_marks_every_time() {
    let a = Bench::new(45.0, true);
    let b = Bench::new(45.0, true);
    assert!(a.marks().len() >= 4, "{}", a.marks().len());
    assert_eq!(a.places(), b.places());
    assert!(a.marks().iter().all(|m| m.heat == 0.0));
    assert!((a.left() - 0.55).abs() < 0.03, "{}", a.left());
    assert!(Bench::new(85.0, true).marks().len() < a.marks().len(), "less damage, fewer marks");
}

#[test]
fn hull_lost_out_of_sight_is_marked_like_damage_seen_late_and_a_slow_drain_is_not() {
    let mut b = Bench::new(100.0, true);
    for _ in 0..20 {
        b.hull[0] -= 2.0;
        b.frames(1);
    }
    assert!(b.marks().is_empty(), "a drain");
    b.hull[0] -= 30.0;
    b.frames(1);
    assert!(!b.marks().is_empty() && b.marks().iter().all(|m| m.heat == 0.0));
    let n = b.marks().len();
    b.hit(12.0, 0.0);
    assert!(b.marks().len() <= n + 1, "a hit tells of its own loss");
}

#[test]
fn the_option_switches_marks_off_at_once_and_on_again_from_the_hull() {
    let mut b = Bench::new(100.0, false);
    b.hit(30.0, 0.0);
    b.frames(2);
    assert!(b.app.world().get::<HullMarks>(b.ship()).is_none() && b.tag().is_none(), "off: no component, no tag");
    assert!(b.app.world().resource::<DamageState>().writes.is_empty(), "off: nothing is written");
    b.set(true);
    b.frames(3);
    assert!(!b.marks().is_empty() && b.tag().is_some());
    b.set(false);
    assert!(b.app.world().get::<HullMarks>(b.ship()).is_none() && b.tag().is_none());
    let state = b.app.world().resource::<DamageState>();
    assert!(state.trees.is_empty() && state.slots.is_empty());
}

#[test]
fn marks_are_limited_and_the_oldest_go() {
    let mut b = Bench::new(100.0, true);
    for _ in 0..60 {
        b.hit(1.6, 0.0);
    }
    assert!(b.marks().len() <= UNIT_MARKS, "{}", b.marks().len());
    assert!(b.app.world().resource::<DamageState>().waiting.is_empty());
}

#[test]
fn many_hits_at_once_are_spread_over_frames() {
    let mut b = Bench::new(100.0, true);
    b.hull[0] = 60.0;
    for _ in 0..40 {
        b.app.world_mut().write_message(SimMsg(SimEvent::Hit {
            target: SHIP, by: ENEMY, weapon: ContentKey::NONE, facing: 0, shield: Fixed::ZERO, hull: Fixed::ONE, at: sta_core::Vec3::ZERO,
        }));
    }
    b.frames(1);
    assert_eq!(b.app.world().resource::<DamageState>().waiting.len(), 40 - FRAME_WORK as usize);
    b.frames(2);
    assert!(b.app.world().resource::<DamageState>().waiting.is_empty());
}

#[test]
fn a_removed_ship_frees_its_slots() {
    let mut b = Bench::new(40.0, true);
    assert_eq!(b.app.world().resource::<DamageState>().slots.len(), 1);
    let ship = b.ship();
    b.app.world_mut().entity_mut(ship).despawn();
    b.frames(1);
    let state = b.app.world().resource::<DamageState>();
    assert!(state.slots.is_empty() && state.trees.is_empty());
    assert_eq!(state.free.len() as u32, state.used);
}

#[test]
fn another_model_gets_the_marks_of_its_hull_anew() {
    let mut b = Bench::new(100.0, true);
    b.hit(40.0, 0.0);
    let old = b.part();
    let node = b.app.world().get::<ChildOf>(old).unwrap().parent();
    b.app.world_mut().entity_mut(old).despawn();
    let new = b.app.world_mut().spawn((ModelPart { node: 0, group: 0, base: Handle::default() }, HullPart::default(), Transform::IDENTITY, ChildOf(node))).id();
    b.frames(4);
    assert!(!b.marks().is_empty() && b.marks().iter().all(|m| m.struck == new && m.heat == 0.0));
    assert!(b.tag().is_some_and(is_mark_tag));
}

#[test]
fn what_is_being_built_is_clean_and_starts_clean() {
    let mut b = Bench::with(30.0, true, |_| {}, Some(0.3));
    b.hit(5.0, 0.0);
    assert!(b.marks().is_empty());
    b.progress = None;
    b.frames(3);
    assert!(b.marks().is_empty(), "finished with little hull: new all the same");
    b.hit(5.0, 0.0);
    assert_eq!(b.marks().len(), 1, "then hits mark it");
}

/// The light of a last-seen copy is a mesh tag too: it stands while it is there, and the marks' tag comes back.
#[test]
fn a_ghosts_light_keeps_the_tag_and_the_marks_return() {
    let mut b = Bench::new(50.0, true);
    let (part, mine) = (b.part(), b.tag().unwrap());
    let light = 0.25f32.to_bits();
    assert!(!is_mark_tag(light));
    b.app.world_mut().entity_mut(part).insert(MeshTag::new(light));
    b.hit(5.0, 0.0);
    b.frames(2);
    assert_eq!(b.tag(), Some(light));
    b.app.world_mut().entity_mut(part).remove::<MeshTag>();
    b.frames(1);
    assert_eq!(b.tag(), Some(mine));
}

#[test]
fn a_grown_hull_gets_the_other_look() {
    let b = Bench::new(50.0, true);
    let marks = b.marks();
    let drawn: Vec<_> = marks.iter().map(|m| (m, &m.on[0])).collect();
    let (metal, living) = (lanes(false, &drawn), lanes(true, &drawn));
    assert_eq!((metal[1][2], living[1][2]), (0.0, 1.0));
    assert!(living[1][1] < metal[1][1], "it cools sooner");
    assert_eq!(metal[2..], living[2..]);
}
