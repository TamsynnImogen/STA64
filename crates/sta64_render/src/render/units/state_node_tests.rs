//! `lights` and the parts of `crew` follow a craft's crew, on authored models, from the view to the drawn node.

use super::*;
use crate::render::construction::{ConstructionDecor, ConstructionEdges, ConstructionPart, sync_reveal};
use bevy::asset::AssetPlugin;
use sta_assets::a2fmt::{Matrix34, spr::SpriteTable};
use sta_assets::model::{Group, LightingMaterial, Maps, Mesh as ModelMesh, Node, NodeKind, SourceFormat};
use sta_content::{Profile, RaceRepair, Rules};
use sta_sim::{Fixed, UnitView, Vec3 as SimVec3};

const ID: EntityId = EntityId(1);
const FAMILY: [Profile; 4] = [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];
/// The sprite node `lamp` and the emitter `plume`.
const TABLE: &[u8] = b"sprite_table\n@referenceWidth=64\n@referenceHeight=64\n@tmaterial=additive\n\
    dot tex 0 0 32 32\n@sprite_node lamp dot const (2,2) (1,1,1) billboard\n\
    @emitter plume\ntype=spray\nsprite=lamp\nfiring_period=0.15\nlifespan=0.7\n@end_emitter\n";

/// A model of `nodes` (name, parent): a sprite node per name starting with `lamp`, an emitter per `plume`, a
/// one-triangle mesh per `mesh`, an empty node for every other.
fn model(nodes: &[(&str, Option<usize>)]) -> Model {
    let mut out: Vec<Node> = nodes
        .iter()
        .map(|&(name, parent)| Node {
            name: name.into(),
            parent,
            children: Vec::new(),
            transform: Matrix34::IDENTITY,
            kind: if name.starts_with("mesh") {
                NodeKind::Mesh(ModelMesh {
                    positions: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
                    uvs: vec![[0.0, 0.0]],
                    groups: vec![Group { material: "plain".into(), blend: "default".into(), maps: Maps::default(), faces: vec![[(0, 0), (1, 0), (2, 0)]] }],
                    two_sided: false,
                    flags: 0,
                })
            } else if name.starts_with("lamp") {
                NodeKind::Sprite
            } else if name.starts_with("plume") {
                NodeKind::Emitter("plume".into())
            } else {
                NodeKind::Null
            },
        })
        .collect();
    for (i, &(_, parent)) in nodes.iter().enumerate() {
        if let Some(p) = parent {
            out[p].children.push(i);
        }
    }
    Model {
        format: SourceFormat::Sod,
        version: 1.93,
        materials: vec![LightingMaterial { name: "plain".into(), ambient: [0.5; 3], diffuse: [0.3; 3], specular: [0.0; 3], power: 1.0, model: 1, self_illuminating: false }],
        nodes: out,
        channels: vec![],
        flipbooks: vec![],
        warnings: vec![],
        pbr: None,
    }
}

/// `n` sprite nodes `lamp_1`.. under `crew`, side by side or each under the one before.
fn with_crew(n: usize, chain: bool) -> Model {
    let names: Vec<String> = (1..=n).map(|i| format!("lamp_{i}")).collect();
    let mut nodes = vec![("root", None), ("damage", Some(0)), ("crew", Some(1))];
    nodes.extend(names.iter().enumerate().map(|(i, name)| (name.as_str(), Some(if chain { 2 + i } else { 2 }))));
    model(&nodes)
}

/// The unit systems that draw a view, over one class `t_craft` of `race` drawn with `model`.
struct Bench {
    app: App,
    key: ContentKey,
    tick: u64,
}

impl Bench {
    fn new(profile: Profile, race: &str, yellow: &[(&str, f64)], model: Model) -> Bench {
        Bench::of_class(profile, "craft", 100, race, yellow, model)
    }

    /// Over a class with this `classLabel` and `crewCost`.
    fn of_class(profile: Profile, class: &str, crew_cost: i32, race: &str, yellow: &[(&str, f64)], model: Model) -> Bench {
        let mut def = sta_content::UnitDef::new("t_craft", class);
        def.model = "t_model".into();
        def.crew = Fixed::from_int(crew_cost);
        def.race = race.into();
        let rows = yellow.iter().map(|&(race, y)| (race.to_owned(), RaceRepair { crew_yellow_status: Some(Fixed::from_f64(y)), ..RaceRepair::default() })).collect();
        let db = sta_content::ContentDb::builder().profile(profile).unit(def).build().unwrap().with_rules(Rules::default().with_race_repairs(rows));
        let key = db.key("t_craft").unwrap();
        let mut models = UnitModels::default();
        models.models.insert("t_model".into(), Some(CachedUnitModel { path: "t_model".into(), model: Arc::new(model), bounds: None, shield: None }));
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_plugins(AssetPlugin::default())
            .init_asset::<Mesh>()
            .init_asset::<StandardMaterial>()
            .init_asset::<Image>()
            .insert_resource(Mounted(sta_vfs::Vfs::default()))
            .insert_resource(ContentRes(Arc::new(db)))
            .insert_resource(SpriteTables(Arc::new(SpriteTable::parse(TABLE))))
            .init_resource::<crate::render::moons::MoonVariants>()
            .init_resource::<TextureCache>()
            .init_resource::<PartCache>()
            .init_resource::<SimEntities>()
            .init_resource::<LocalPlayer>()
            .init_resource::<ConstructionEdges>()
            .insert_resource(models)
            .insert_resource(SimLink::new(Box::new(sta_sim::Sim::new(0)), Box::new(sta_sim::command::LocalRouter::new()), PlayerId(0)))
            .add_systems(Update, (sync_units, attach_models, show_damage).chain())
            .add_systems(PostUpdate, sync_reveal);
        Bench { app, key, tick: 0 }
    }

    /// Draw a view with the unit at `crew` (now, full), after `edit`.
    fn show_as(&mut self, crew: Option<[f64; 2]>, edit: impl FnOnce(&mut WorldView)) {
        self.tick += 1;
        let unit = UnitView {
            id: ID,
            def: self.key,
            owner: PlayerId(1),
            pos: SimVec3::ZERO,
            heading: (Fixed::ZERO, Fixed::ONE),
            speed: Fixed::ZERO,
            hull: [Fixed::from_int(100); 2],
            shields: [[Fixed::ZERO; 2]; 4],
            crew: crew.map(|c| c.map(Fixed::from_f64)),
            energy: None,
            autonomy: None,
            flags: UnitFlags::default(),
            progress: None,
        };
        let mut view = WorldView { tick: self.tick, units: vec![unit], ..WorldView::default() };
        edit(&mut view);
        self.app.world_mut().resource_mut::<SimLink>().feed(Arc::new(view));
        self.app.update();
    }

    fn show(&mut self, crew: Option<[f64; 2]>) {
        self.show_as(crew, |_| ());
    }

    fn node(&mut self, name: &str) -> Entity {
        let world = self.app.world_mut();
        let mut names = world.query::<(Entity, &Name)>();
        names.iter(world).find(|(_, n)| n.as_str() == name).unwrap_or_else(|| panic!("no node {name}")).0
    }

    /// Whether `e` shows: no hidden entity from it up to the unit.
    fn visible(&self, e: Entity) -> bool {
        let world = self.app.world();
        let mut at = Some(e);
        while let Some(e) = at {
            if world.get::<Visibility>(e) == Some(&Visibility::Hidden) {
                return false;
            }
            at = world.get::<ChildOf>(e).map(|up| up.parent());
        }
        true
    }

    /// The sprites drawn, by the name of their node.
    fn lamps(&mut self) -> Vec<String> {
        let world = self.app.world_mut();
        let mut quads = world.query_filtered::<(Entity, &ChildOf), With<Mesh3d>>();
        let quads: Vec<(Entity, Entity)> = quads.iter(world).map(|(e, up)| (e, up.parent())).collect();
        let mut out: Vec<String> = quads.into_iter().filter(|&(e, _)| self.visible(e)).map(|(_, up)| self.app.world().get::<Name>(up).unwrap().to_string()).collect();
        out.sort();
        out
    }

    /// The numbers of the crew parts drawn at `percent` crew.
    fn parts(&mut self, percent: f64) -> Vec<usize> {
        self.show(Some([percent, 100.0]));
        self.lamps().iter().map(|n| n.strip_prefix("lamp_").unwrap().parse().unwrap()).collect()
    }
}

/// Crew shares just above and below each step of a `crewYellowStatus` of 0.5, with the number of parts showing in the
/// Armada II family and in Armada I.
const STEPS: [(f64, usize, usize); 12] =
    [(100.0, 0, 0), (51.0, 0, 0), (49.0, 1, 0), (41.0, 1, 0), (39.0, 2, 1), (31.0, 2, 1), (29.0, 3, 2), (21.0, 3, 2), (19.0, 4, 3), (11.0, 4, 3), (9.0, 5, 4), (0.0, 5, 4)];

#[test]
fn crew_parts_appear_one_by_one_as_crew_is_lost_and_go_again_as_it_returns() {
    for profile in FAMILY {
        let mut flat = Bench::new(profile, "race", &[], with_crew(5, false));
        let mut chain = Bench::new(profile, "race", &[], with_crew(5, true));
        for &(percent, n, _) in STEPS.iter().chain(STEPS.iter().rev()) {
            assert_eq!(flat.parts(percent), (6 - n..=5).collect::<Vec<_>>(), "{profile:?}: side by side, the last in the file first, at {percent}");
            assert_eq!(chain.parts(percent), (1..=n).collect::<Vec<_>>(), "{profile:?}: a chain from the top, at {percent}");
        }
    }
}

/// Armada I counts the `crew` node itself as the first part: one step later, and the last of five never shows.
#[test]
fn armada_one_shows_each_crew_part_one_step_later() {
    let mut chain = Bench::new(Profile::Sta1Classic, "race", &[], with_crew(5, true));
    for &(percent, _, n) in STEPS.iter().chain(STEPS.iter().rev()) {
        assert_eq!(chain.parts(percent), (1..=n).collect::<Vec<_>>(), "at {percent}");
    }
}

/// In the Armada II family a starbase shows its first part only at a much smaller crew share, in the same fifths;
/// other stations, and starbases elsewhere, follow the race's value.
#[test]
fn a_starbase_counts_against_a_part_of_the_race_value() {
    let bench = |profile, class| Bench::of_class(profile, class, 100, "race", &[], with_crew(5, true));
    for profile in FAMILY {
        let mut base = bench(profile, "starbase");
        for (percent, n) in [(49.0, 0), (9.6, 0), (9.4, 1), (7.7, 1), (7.5, 2), (5.6, 3), (3.7, 4), (1.8, 5), (0.0, 5)] {
            assert_eq!(base.parts(percent), (1..=n).collect::<Vec<_>>(), "{profile:?} at {percent}");
        }
        assert_eq!(bench(profile, "shipyard").parts(49.0), [1], "{profile:?}: another station");
    }
    assert_eq!(bench(Profile::Sta1Classic, "starbase").parts(39.0), [1]);
    assert_eq!(bench(Profile::Native, "starbase").parts(49.0), [1]);
}

/// A class with `crewCost` 0 but crew places counts as fully crewed in the Armada II family, and by its crew elsewhere.
#[test]
fn a_class_without_crew_cost_shows_no_crew_part_in_the_armada_two_family() {
    let bench = |profile| Bench::of_class(profile, "craft", 0, "race", &[], with_crew(5, true));
    for profile in FAMILY {
        assert_eq!(bench(profile).parts(5.0), [0usize; 0], "{profile:?}");
    }
    assert_eq!(bench(Profile::Sta1Classic).parts(35.0), [1]);
    assert_eq!(bench(Profile::Native).parts(45.0), [1]);
}

/// Armada I switches the `crew` node itself as the first part; the Armada II family leaves it shown.
#[test]
fn armada_one_hides_the_crew_node_itself_above_the_race_value() {
    for (profile, above) in [(Profile::Sta1Classic, false), (Profile::Sta2Classic, true)] {
        let mut bench = Bench::new(profile, "race", &[], with_crew(5, true));
        for (percent, shown) in [(51.0, above), (49.0, true)] {
            bench.show(Some([percent, 100.0]));
            let crew = bench.node("crew");
            assert_eq!(bench.visible(crew), shown, "{profile:?} at {percent}");
        }
    }
}

/// More parts than steps: with no crew left, the first ones of the file never come up.
#[test]
fn six_crew_parts_side_by_side_show_the_last_ones() {
    let mut six = Bench::new(Profile::Sta2Classic, "race", &[], with_crew(6, false));
    assert_eq!(six.parts(0.65 * 50.0), [5, 6]);
    assert_eq!(six.parts(0.0), [2, 3, 4, 5, 6]);
}

/// The steps scale with the `crewYellowStatus` of the unit's own race, a script's race for it included.
#[test]
fn the_race_moves_the_crew_steps() {
    const RACES: [(&str, f64); 3] = [("low", 0.4), ("high", 0.7), ("zero", 0.0)];
    let bench = |race: &str| Bench::new(Profile::Sta2Classic, race, &RACES, with_crew(5, true));
    let mut low = bench("low");
    assert_eq!(low.parts(41.0), [0usize; 0]);
    assert_eq!(low.parts(39.0), [1]);
    assert_eq!(low.parts(33.0), [1]);
    assert_eq!(low.parts(31.0), [1, 2]);
    let mut high = bench("high");
    assert_eq!(high.parts(71.0), [0usize; 0]);
    assert_eq!(high.parts(69.0), [1]);
    assert_eq!(high.parts(7.0), [1, 2, 3, 4, 5]);
    let mut zero = bench("zero");
    assert_eq!(zero.parts(1.0), [0usize; 0]);
    assert_eq!(zero.parts(0.0), [1, 2, 3, 4, 5], "all at once when the crew is gone");
    let mut taken = bench("low");
    taken.show_as(Some([60.0, 100.0]), |view| view.attrs.races = vec![(ID, "high".into())]);
    assert_eq!(taken.lamps(), ["lamp_1"]);
}

/// A unit without crew counts as fully crewed and is no derelict.
#[test]
fn a_unit_without_crew_shows_its_lights_and_no_crew_part() {
    let nodes = [("root", None), ("lights", Some(0)), ("lamp_l", Some(1)), ("crew", Some(0)), ("lamp_c", Some(3))];
    for profile in [Profile::Sta1Classic, Profile::Sta2Classic] {
        for crew in [None, Some([0.0, 0.0])] {
            let mut bench = Bench::new(profile, "race", &[], model(&nodes));
            bench.show(crew);
            assert_eq!(bench.lamps(), ["lamp_l"], "{profile:?} {crew:?}");
        }
    }
}

/// A derelict loses everything under `lights`, sprites and meshes, and has it back with its crew; a ship the map
/// view drew itself follows as well. A file without `lights` uses `light`.
#[test]
fn running_lights_go_out_on_a_derelict_and_come_back_with_its_crew() {
    for name in ["lights", "Light"] {
        for profile in FAMILY.into_iter().chain([Profile::Sta1Classic, Profile::Native]) {
            let nodes = [("root", None), ("mesh_hull", Some(0)), (name, Some(0)), ("lamp_a", Some(2)), ("group", Some(2)), ("lamp_b", Some(4)), ("mesh_l", Some(2))];
            let mut bench = Bench::new(profile, "race", &[], model(&nodes));
            let all = ["lamp_a", "lamp_b"];
            for (crew, lit) in [(100.0, true), (1.0, true), (0.5, false), (0.0, false), (20.0, true)] {
                bench.show(Some([crew, 100.0]));
                assert_eq!(bench.lamps().iter().filter(|n| n.starts_with("lamp")).cloned().collect::<Vec<_>>(), if lit { &all[..] } else { &[] }, "{profile:?} {name} at {crew} crew");
                let (hull, mesh) = (bench.node("mesh_hull"), bench.node("mesh_l"));
                assert!(bench.visible(hull));
                assert_eq!(bench.visible(mesh), lit, "{profile:?} {name} at {crew} crew");
            }
        }
    }
    let model = model(&[("root", None), ("light", Some(0)), ("lights", Some(0))]);
    assert_eq!(model.lights_node(), Some(2), "`lights` comes before `light`");
}

/// The root the map view made for its own object gets the crew state from the view too.
#[test]
fn a_ship_the_map_view_drew_follows_its_crew() {
    let mut bench = Bench::new(Profile::Sta1Classic, "race", &[], with_crew(5, true));
    let key = bench.key;
    let root = bench.app.world_mut().spawn((SimEntity(ID), NeedsModel(key), TeamColour(Color::WHITE), Transform::IDENTITY, Visibility::default())).id();
    assert_eq!(bench.parts(5.0), [1, 2, 3, 4]);
    assert_eq!(bench.app.world().resource::<SimEntities>().0[&ID], root);
    assert_eq!(bench.parts(35.0), [1]);
}

/// The nodes are written when the crew changes, not once per view or frame.
#[test]
fn nothing_is_written_while_the_crew_stays() {
    let mut bench = Bench::new(Profile::Sta2Classic, "race", &[], with_crew(5, true));
    bench.show(Some([30.0, 100.0]));
    let part = bench.node("lamp_1");
    let root = bench.app.world().resource::<SimEntities>().0[&ID];
    let ticks = |b: &Bench| {
        let world = b.app.world();
        (world.entity(root).get_change_ticks::<CrewState>().unwrap().changed, world.entity(part).get_change_ticks::<Visibility>().unwrap().changed)
    };
    let before = ticks(&bench);
    for _ in 0..3 {
        bench.show(Some([30.0, 100.0]));
    }
    assert_eq!(ticks(&bench), before);
}

/// A station's lights take part in its build-up: their meshes count in the reveal and show from the start, their
/// sprites come with the finished building. The crew parts take none, and the end of the build-up does not bring
/// them up, an emitter among them included.
#[test]
fn a_build_up_shows_the_lights_and_never_the_crew_parts() {
    let nodes = [("root", None), ("mesh_hull", Some(0)), ("lights", Some(0)), ("mesh_l", Some(2)), ("lamp_l", Some(2)), ("crew", Some(0)), ("plume_c", Some(5)), ("lamp_c", Some(5)), ("mesh_c", Some(5))];
    let mut bench = Bench::new(Profile::Sta2Classic, "race", &[], model(&nodes));
    let building = |view: &mut WorldView| view.units[0].progress = Some(Fixed::from_f64(0.5));
    bench.show_as(Some([100.0, 100.0]), building);
    let (lights, mesh, plume) = (bench.node("lights"), bench.node("mesh_l"), bench.node("plume_c"));
    assert!(bench.visible(lights) && bench.visible(mesh), "the lights node shows from the start");
    assert!(!bench.lamps().iter().any(|n| n == "lamp_l"), "its sprites wait for the finished building");
    assert!(!bench.visible(plume));
    let world = bench.app.world_mut();
    let mut parts = world.query::<(&ConstructionPart, &ChildOf)>();
    let mut revealed: Vec<_> = parts.iter(world).map(|(part, up)| (world.get::<Name>(up.parent()).unwrap().to_string(), part.source.faces.as_ref().expect("a face-limit reveal").total)).collect();
    revealed.sort();
    assert_eq!(revealed.iter().filter(|(n, _)| n != "mesh_c").cloned().collect::<Vec<_>>(), [("mesh_hull".to_owned(), 2), ("mesh_l".to_owned(), 2)]);
    bench.show(Some([100.0, 100.0]));
    bench.app.update();
    assert!(bench.lamps().iter().any(|n| n == "lamp_l"));
    let crew = ["plume_c", "lamp_c", "mesh_c"].map(|n| bench.node(n));
    assert!(crew.iter().all(|&e| !bench.visible(e)), "no crew part at full crew");
    let world = bench.app.world_mut();
    assert_eq!(world.query::<&ConstructionDecor>().iter(world).count(), 0);
}

/// A picture of a craft (a hull in a yard) keeps its lights and leaves the crew parts out.
#[test]
fn a_picture_of_a_craft_shows_its_lights() {
    let nodes = [("root", None), ("lights", Some(0)), ("lamp_l", Some(1)), ("crew", Some(0)), ("lamp_c", Some(3))];
    let mut bench = Bench::new(Profile::Sta2Classic, "race", &[], model(&nodes));
    let key = bench.key;
    bench.app.world_mut().spawn((NeedsModel(key), crate::render::construction::ConstructionPreview(1.0), TeamColour(Color::WHITE), Transform::IDENTITY, Visibility::default()));
    bench.app.update();
    assert_eq!(bench.lamps(), ["lamp_l"]);
}

/// The parts under `borg` show on a craft whose own race is the Borg one, whoever owns it, and follow that race when
/// a capture or a script changes it.
#[test]
fn borg_parts_follow_the_crafts_own_race() {
    let nodes = [("root", None), ("mesh_hull", Some(0)), ("damage", Some(0)), ("Borg", Some(2)), ("mesh_implant", Some(3)), ("lamp_b", Some(3))];
    let lamps = |bench: &mut Bench| bench.lamps().into_iter().filter(|n| n.starts_with("lamp")).collect::<Vec<_>>();
    for profile in FAMILY.into_iter().chain([Profile::Sta1Classic, Profile::Native]) {
        let mut own = Bench::new(profile, "borg", &[], model(&nodes));
        own.show(Some([100.0, 100.0]));
        let implant = own.node("mesh_implant");
        assert!(own.visible(implant), "{profile:?}: a class of that race");
        assert_eq!(lamps(&mut own), ["lamp_b"], "{profile:?}");

        let mut other = Bench::new(profile, "Borg", &[], model(&nodes));
        other.show(Some([100.0, 100.0]));
        assert!(lamps(&mut other).is_empty(), "{profile:?}: the name is compared as written");
        let hull = other.node("mesh_hull");
        assert!(other.visible(hull));
        // Boarded from a craft of that race: drawn anew with the parts, and without them once it is taken back.
        other.show_as(Some([100.0, 100.0]), |view| view.attrs.races = vec![(ID, "borg".into())]);
        other.show_as(Some([100.0, 100.0]), |view| view.attrs.races = vec![(ID, "borg".into())]);
        assert_eq!(lamps(&mut other), ["lamp_b"], "{profile:?}: captured");
        other.show(Some([100.0, 100.0]));
        other.show(Some([100.0, 100.0]));
        assert!(lamps(&mut other).is_empty(), "{profile:?}: taken back");
        let hull = other.node("mesh_hull");
        assert!(other.visible(hull), "{profile:?}: the hull is drawn after the change");
    }
}

/// A planet or a background object a script placed never has the assimilated look, whatever race its class or a script
/// gives it, and keeps its drawing.
#[test]
fn scenery_never_has_the_assimilated_look() {
    let nodes = [("root", None), ("mesh_body", Some(0)), ("damage", Some(0)), ("borg", Some(2)), ("lamp_b", Some(3))];
    for profile in FAMILY.into_iter().chain([Profile::Sta1Classic, Profile::Native]) {
        for class in ["planet_obj", "background_obj"] {
            let mut bench = Bench::of_class(profile, class, 0, "borg", &[], model(&nodes));
            bench.show(None);
            let body = bench.node("mesh_body");
            assert!(!bench.lamps().contains(&"lamp_b".to_owned()), "{profile:?} {class}: by its class");
            for race in ["other", "borg"] {
                for _ in 0..2 {
                    bench.show_as(None, |view| view.attrs.races = vec![(ID, race.into())]);
                }
                assert_eq!(bench.node("mesh_body"), body, "{profile:?} {class}: not drawn anew");
            }
            assert!(!bench.lamps().contains(&"lamp_b".to_owned()), "{profile:?} {class}: by a script");
        }
    }
}

/// The tracks of a unit whose class sets no `animation` move with its whole model, which rests, also where its model hangs on a pivot of its
/// own (a planet, a black hole, a moon, a nebula). STA64's own content keeps looping them.
#[test]
fn keyless_scenery_on_a_pivot_rests_its_repeating_tracks() {
    use crate::render::anim::{ModelMotions, WithModel, whole_models};
    for profile in FAMILY.into_iter().chain([Profile::Sta1Classic, Profile::Native]) {
        for class in ["planet_obj", "blackhole_obj", "scrap", "nebula_obj", "background_obj", "craft"] {
            let mut model = model(&[("root", None), ("mesh_body", Some(0))]);
            let key = |x| Matrix34 { m: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, x, 0.0, 0.0] };
            model.channels = vec![sta_assets::model::Channel { node: "mesh_body".into(), period: 1.0, keys: sta_assets::model::Keys::Matrix(vec![key(5.0), key(9.0), key(5.0)]) }];
            let mut bench = Bench::of_class(profile, class, 0, "", &[], model);
            bench.app.init_resource::<ModelMotions>().add_message::<crate::sim_link::SimMsg>();
            if !bench.app.world().contains_resource::<crate::clock::AnimClock>() {
                bench.app.init_resource::<crate::clock::AnimClock>();
            }
            bench.app.add_systems(Update, whole_models().after(attach_models));
            bench.show(None);
            bench.app.update();
            let body = bench.node("mesh_body");
            let world = bench.app.world();
            assert!(world.get::<model_scene::NodeAnim>(body).is_some(), "{profile:?} {class}: the body has its track");
            let original = profile != Profile::Native;
            assert_eq!(world.get::<WithModel>(body).is_some(), original, "{profile:?} {class}");
            if original {
                assert_eq!(world.get::<Transform>(body).unwrap().translation.x, 5.0, "{profile:?} {class}: on its first key");
            }
            // A picture of the class that is no unit: a placement ghost, a hull in its yard, a disguise.
            let key = bench.key;
            let picture = bench.app.world_mut().spawn((NeedsModel(key), TeamColour(Color::WHITE), Transform::IDENTITY, Visibility::default())).id();
            bench.app.update();
            bench.app.update();
            let world = bench.app.world_mut();
            let mut nodes = world.query_filtered::<(Entity, Has<WithModel>), With<model_scene::NodeAnim>>();
            let of_picture: Vec<bool> = nodes.iter(world).filter(|(e, _)| {
                let mut at = *e;
                while let Some(up) = world.get::<ChildOf>(at) {
                    at = up.parent();
                }
                at == picture
            }).map(|(_, whole)| whole).collect();
            assert_eq!(of_picture, [original], "{profile:?} {class}: a picture");
        }
    }
}

/// A ship the map view placed is drawn anew when its race changes sides, with the parts under `borg` and again without.
#[test]
fn a_ship_the_map_view_placed_is_drawn_anew_when_it_is_taken() {
    let nodes = [("root", None), ("mesh_hull", Some(0)), ("damage", Some(0)), ("borg", Some(2)), ("lamp_b", Some(3))];
    for profile in FAMILY.into_iter().chain([Profile::Sta1Classic, Profile::Native]) {
        let mut bench = Bench::new(profile, "other", &[], model(&nodes));
        let placed = bench.app.world_mut().spawn((SimEntity(ID), assimilated::Assimilated(false), Transform::IDENTITY, Visibility::default())).id();
        bench.show(Some([100.0, 100.0]));
        assert_eq!(bench.app.world().resource::<SimEntities>().0[&ID], placed, "{profile:?}: as the map placed it");
        for _ in 0..2 {
            bench.show_as(Some([100.0, 100.0]), |view| view.attrs.races = vec![(ID, "borg".into())]);
        }
        assert!(bench.app.world().get_entity(placed).is_err(), "{profile:?}");
        let world = bench.app.world_mut();
        assert_eq!(world.query::<&SimEntity>().iter(world).count(), 1, "{profile:?}: one drawing of it");
        assert!(bench.lamps().contains(&"lamp_b".to_owned()), "{profile:?}: taken");
        for _ in 0..2 {
            bench.show(Some([100.0, 100.0]));
        }
        assert!(!bench.lamps().contains(&"lamp_b".to_owned()), "{profile:?}: taken back");
    }
}
