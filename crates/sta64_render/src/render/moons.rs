//! Resource moons drawn with their game models (RND-16).
//!
//! A map places a moon as a `trigger_<resource>` object (`trigger_dilithium`,
//! `trigger_tritanium`, ...), a craft-class marker whose own SOD holds only the
//! editor's letter. In the game that marker carries one weapon of class
//! `replaceweapon` (`triggerW_dilithium`) that, when the map starts, swaps the
//! marker for another object: `replacement0class<N>` lists the candidate ODFs
//! (`map_dilithium_moon1` .. `4`, each a `scrap`-class node with a `resource`
//! and the moon's SOD as its model), one of which is picked; `replacement1class0`
//! is a second object put beside it (the `hook_*` mining hook, a craft with no
//! model of its own to draw).
//!
//! The renderer does the same swap: [`moon_for`] reads the replace weapon and
//! returns the moon definition to draw in the marker's place, picking among the
//! variants by the object's id. The sim makes the same pick when it places the
//! map (`sta_content::map::moon_variants`): the node it mines from is the moon
//! itself, a `scrap`-class resource, not the marker. Nothing here is named
//! after a resource, so mods with other triggers or more variants work
//! unchanged.
//!
//! A mined moon shows what is left of it ([`ResourceShare`]): it shrinks, and its glow shell darkens.

use std::collections::HashMap;

use bevy::mesh::MeshTag;
use bevy::prelude::*;
use sta_content::{ContentDb, ContentKey, OdfIndex, Profile, UnitDef};
use sta_vfs::Vfs;

use crate::render::fog_objects::GhostLight;
use crate::render::rock::{MoonKind, MoonPart};
use crate::sim_link::{ContentRes, SimEntities, SimLink};

/// The moon variants each marker definition can turn into, read once per
/// definition from the weapon ODFs.
#[derive(Resource, Default)]
pub struct MoonVariants {
    index: Option<OdfIndex>,
    cache: HashMap<ContentKey, Vec<ContentKey>>,
}

impl MoonVariants {
    /// The moon definition to draw for `def` (placed as entity `seed`), or
    /// `None` when `def` is not a moon marker.
    pub fn moon_for<'a>(
        &mut self,
        vfs: &Vfs,
        db: &'a ContentDb,
        def: &UnitDef,
        seed: u64,
    ) -> Option<&'a UnitDef> {
        let variants = self.cache.entry(def.key).or_insert_with(|| {
            let index = self.index.get_or_insert_with(|| OdfIndex::build(vfs).0);
            variants_of(db, def, &mut |n, v| index.load(vfs, n, v))
        });
        if variants.is_empty() {
            return None;
        }
        db.unit(variants[(seed % variants.len() as u64) as usize])
    }
}

/// The candidate moon definitions `def` is replaced by: for each of its
/// weapons that is a `replaceweapon`, the `replacement0class<N>` ODFs (N from
/// 0 up, until one is missing) that the database defines as resource nodes.
/// Empty for anything that is not a moon marker.
pub fn variants_of(
    db: &ContentDb,
    def: &UnitDef,
    load: &mut dyn FnMut(&str, usize) -> Option<String>,
) -> Vec<ContentKey> {
    // The sim places the same moon (`sta_content::map::moon_variants`), picked by the object's id.
    sta_content::map::moon_variants(db, def, &mut |n| {
        sta_content::odf::resolve_exact_for_profile(n, db.profile(), load).ok().map(std::sync::Arc::new)
    })
}

/// Whether a resource moon shows the share of its resource that is left, by its size and its glow.
fn moons_show_their_share(profile: Profile) -> bool {
    match profile {
        // Read from the executable, static; the size of a mined moon and its glow are not measured.
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
        // Not read: interim, the full size and glow.
        Profile::Sta1Classic => false,
        // STA64's own choice.
        Profile::Native => false,
    }
}

/// The share (0 to 1) of its resource a moon has left, on the entity drawn for it.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct ResourceShare(pub f32);

impl ResourceShare {
    /// The scale the moon is drawn at: half its size when nothing is left (read from the executable, static).
    pub fn scale(self) -> f32 {
        0.5 + 0.5 * self.0
    }

    /// The tag on the glow shell's mesh: the factor on its linear light (see `hulls.wesl`), which scales the displayed
    /// colour by the share. Never the bits of zero, which mean no factor.
    fn tag(self) -> MeshTag {
        MeshTag::new(self.0.powf(2.2).max(1.0e-6).to_bits())
    }
}

/// Keep the [`ResourceShare`] of every drawn moon (`classLabel = scrap` with a resource) at what the sim says.
pub(crate) fn follow_shares(mut commands: Commands, link: Res<SimLink>, content: Res<ContentRes>, map: Res<SimEntities>, mut shares: Query<&mut ResourceShare>) {
    if !moons_show_their_share(content.0.profile()) {
        return;
    }
    for node in link.nodes() {
        let Some(&e) = map.0.get(&node.entity) else { continue };
        if !link.curr().unit(node.entity).and_then(|u| content.0.unit(u.def)).is_some_and(|d| d.class.0.eq_ignore_ascii_case("scrap")) {
            continue;
        }
        let (left, start) = (node.amount.to_f32(), node.start.to_f32());
        let now = ResourceShare(if node.infinite || start <= 0.0 { 1.0 } else { (left / start).clamp(0.0, 1.0) });
        match shares.get_mut(e) {
            Ok(mut was) => {
                was.set_if_neq(now);
            }
            Err(_) => {
                commands.entity(e).try_insert(now);
            }
        }
    }
}

/// Darken the glow shell of each moon with its share (rule: read from the executable, static). A moon out of sight has
/// the tags of its still copy (`fog_objects::tag_ghost_meshes`), which are left alone. Every frame, over the few moon
/// parts: the still copy's end takes the tags off again, and the shell gets its own back in the next frame.
pub(crate) fn darken_shells(
    mut commands: Commands,
    shares: Query<&ResourceShare, Without<GhostLight>>,
    parents: Query<&ChildOf>,
    parts: Query<(Entity, &MoonPart, Option<&MeshTag>)>,
) {
    for (e, part, tag) in &parts {
        if part.kind != MoonKind::Shell {
            continue;
        }
        let Some(share) = parents.iter_ancestors(e).find_map(|a| shares.get(a).ok()) else { continue };
        let want = share.tag();
        // A whole moon needs no tag.
        if tag.map_or(share.0 < 1.0, |t| t.value != want.value) {
            commands.entity(e).try_insert(want);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sta_sim::EntityId;

    /// One view with fixed resource nodes: `(id, amount, start, infinite)`.
    struct Mined(std::sync::Arc<sta_sim::WorldView>, Vec<(u32, i32, i32, bool)>);
    impl sta_sim::source::WorldSource for Mined {
        sta_sim::stateless_source!(movement_plan path_debug placement_edits production_view cargo_view recycle_view system_view weapon_waits impulse_caps snapshot);
        fn step(&mut self, _: &[sta_sim::command::Command]) -> sta_sim::TickOutput {
            sta_sim::TickOutput { view: self.0.clone(), events: Vec::new() }
        }
        fn view(&self) -> std::sync::Arc<sta_sim::WorldView> {
            self.0.clone()
        }
        fn node_view(&self) -> Vec<sta_sim::economy::view::NodeView> {
            let n = sta_sim::Fixed::from_int;
            self.1
                .iter()
                .map(|&(id, amount, start, infinite)| sta_sim::economy::view::NodeView { entity: EntityId(id), resource: 0, amount: n(amount), start: n(start), infinite })
                .collect()
        }
    }

    fn unit(id: u32, def: ContentKey) -> sta_sim::UnitView {
        use sta_sim::Fixed;
        sta_sim::UnitView {
            id: EntityId(id),
            def,
            owner: sta_sim::world::NEUTRAL,
            pos: sta_sim::Vec3::ZERO,
            heading: (Fixed::ZERO, Fixed::ONE),
            speed: Fixed::ZERO,
            hull: [Fixed::from_int(100); 2],
            shields: [[Fixed::ZERO; 2]; 4],
            crew: None,
            energy: None,
            autonomy: None,
            flags: sta_sim::view::UnitFlags::default(),
            progress: None,
        }
    }

    /// A mined moon is drawn smaller, down to half its size, and its shell darker; a whole or endless moon and a
    /// resource cloud are not touched, and Armada I and Native keep every moon whole.
    #[test]
    fn a_mined_moon_shrinks_and_its_glow_shell_darkens() {
        use crate::clock::{AnimClock, ClockMode};
        for (profile, shown) in [
            (Profile::Sta1Classic, false),
            (Profile::Sta2Classic, true),
            (Profile::Fo3, true),
            (Profile::FleetOps4, true),
            (Profile::Fo4, true),
            (Profile::Native, false),
        ] {
            let db = ContentDb::builder().profile(profile).unit(UnitDef::new("t_moon", "scrap")).unit(UnitDef::new("t_cloud", "latinum")).build().unwrap();
            let (moon, cloud) = (db.key("t_moon").unwrap(), db.key("t_cloud").unwrap());
            let view = sta_sim::WorldView { units: vec![unit(1, moon), unit(2, moon), unit(3, moon), unit(4, moon), unit(5, cloud)], ..default() };
            // Half left, nothing left, whole, endless, and a half-empty cloud.
            let nodes = vec![(1, 50, 100, false), (2, 0, 100, false), (3, 100, 100, false), (4, 10, 100, true), (5, 50, 100, false)];
            let source = Mined(std::sync::Arc::new(view), nodes);
            let mut app = App::new();
            app.add_plugins(MinimalPlugins)
                .insert_resource(SimLink::new(Box::new(source), Box::new(sta_sim::command::LocalRouter::new()), sta_sim::PlayerId::BENCH))
                .insert_resource(AnimClock::new(ClockMode::Bench { step: 0.0 }, 0))
                .insert_resource(ContentRes(std::sync::Arc::new(db)))
                .init_resource::<SimEntities>()
                .add_systems(Update, (follow_shares, crate::render::units::place, darken_shells).chain());
            let mut drawn = Vec::new();
            for id in 1..=5 {
                let root = app.world_mut().spawn((crate::sim_link::SimEntity(EntityId(id)), Transform::IDENTITY)).id();
                let pivot = app.world_mut().spawn((Transform::IDENTITY, ChildOf(root))).id();
                let [shell, rock] = [MoonKind::Shell, MoonKind::Rock]
                    .map(|kind| app.world_mut().spawn((MoonPart { source: Handle::default(), kind }, Transform::IDENTITY, ChildOf(pivot))).id());
                app.world_mut().resource_mut::<SimEntities>().0.insert(EntityId(id), root);
                drawn.push((root, shell, rock));
            }
            app.update();
            app.update();
            let scale = |i: usize| app.world().get::<Transform>(drawn[i].0).unwrap().scale;
            let glow = |i: usize| app.world().get::<MeshTag>(drawn[i].1).map(|t| f32::from_bits(t.value));
            let [half, gone] = if shown { [0.75, 0.5] } else { [1.0, 1.0] };
            assert_eq!([scale(0), scale(1)], [Vec3::splat(half), Vec3::splat(gone)], "{profile:?}");
            if shown {
                assert!((glow(0).unwrap() - 0.5f32.powf(2.2)).abs() < 1e-6, "{profile:?}: half the displayed colour");
                assert!(glow(1).is_some_and(|g| g > 0.0 && g < 1e-3), "{profile:?}: dark, and not the tag that means none");
            } else {
                assert_eq!([glow(0), glow(1)], [None, None], "{profile:?}");
            }
            for i in 2..5 {
                assert_eq!((scale(i), glow(i)), (Vec3::ONE, None), "{profile:?}: object {}", i + 1);
            }
            assert!(drawn.iter().all(|d| app.world().get::<MeshTag>(d.2).is_none()), "{profile:?}: the rock keeps its light");
            // In sight again after a still copy, whose end took every tag off: the shell is dark again, the share unchanged.
            app.world_mut().entity_mut(drawn[0].1).remove::<MeshTag>();
            app.update();
            app.update();
            let back = app.world().get::<MeshTag>(drawn[0].1).map(|t| f32::from_bits(t.value));
            assert_eq!(back.is_some_and(|g| (g - 0.5f32.powf(2.2)).abs() < 1e-6), shown, "{profile:?}: the tag comes back");
        }
    }

    /// A moon's own size replaces a script's scale, as every class that scales itself does.
    #[test]
    fn a_moon_scale_wins_over_a_script_scale() {
        use crate::clock::{AnimClock, ClockMode};
        let n = sta_sim::Fixed::from_int;
        let mut view = sta_sim::WorldView { units: vec![unit(1, ContentKey::NONE)], ..default() };
        view.appearance.script_scales.push((EntityId(1), [n(2), n(2), n(2)]));
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(SimLink::new(Box::new(Mined(std::sync::Arc::new(view), Vec::new())), Box::new(sta_sim::command::LocalRouter::new()), sta_sim::PlayerId::BENCH))
            .insert_resource(AnimClock::new(ClockMode::Bench { step: 0.0 }, 0))
            .add_systems(Update, crate::render::units::place);
        let moon = app.world_mut().spawn((crate::sim_link::SimEntity(EntityId(1)), ResourceShare(0.5), Transform::IDENTITY)).id();
        app.update();
        assert_eq!(app.world().get::<Transform>(moon).unwrap().scale, Vec3::splat(0.75));
    }


    fn db() -> (ContentDb, ContentKey) {
        let mut marker = UnitDef::new("trigger_dilithium", "craft");
        marker.raw = std::sync::Arc::new(
            sta_odf::resolve("trigger_dilithium", &mut |_| {
                Some("weapon1 = \"triggerW_dilithium\"\nclassLabel = \"craft\"\n".to_owned())
            })
            .unwrap(),
        );
        let mut moon1 = UnitDef::new("map_dilithium_moon1", "scrap");
        moon1.resource = Some(0);
        let mut moon2 = UnitDef::new("map_dilithium_moon2", "scrap");
        moon2.resource = Some(0);
        let hook = UnitDef::new("hook_dilithiumsource", "craft");
        let db = ContentDb::builder()
            .unit(marker)
            .unit(moon1)
            .unit(moon2)
            .unit(hook)
            .build()
            .unwrap();
        let k = db.key("trigger_dilithium").unwrap();
        (db, k)
    }

    fn weapon(name: &str, _v: usize) -> Option<String> {
        name.eq_ignore_ascii_case("triggerW_dilithium.odf").then(|| {
            "replacement0class0 = \"map_dilithium_moon1\"\nreplacement0class1 = \"map_dilithium_moon2\"\nreplacement1class0 = \"hook_dilithiumsource\"\nclassLabel = \"replaceweapon\"\n".to_owned()
        })
    }

    #[test]
    fn a_marker_turns_into_its_moon_variants_not_the_hook() {
        let (db, k) = db();
        let def = db.unit(k).unwrap();
        let names: Vec<_> = variants_of(&db, def, &mut weapon)
            .into_iter()
            .map(|v| db.unit(v).unwrap().odf.clone())
            .collect();
        assert_eq!(names, ["map_dilithium_moon1", "map_dilithium_moon2"]);
    }

    #[test]
    fn other_units_are_not_markers() {
        let (db, _) = db();
        let moon = db.unit(db.key("map_dilithium_moon1").unwrap()).unwrap();
        assert!(variants_of(&db, moon, &mut weapon).is_empty());
    }

    /// Install-gated (skipped when an install is absent): on every map of FO4,
    /// FO, DW and A2, each `trigger_*` object that carries a weapon (a moon
    /// marker) has moon variants, each with a model file that is not an editor
    /// marker's, and every resource object placed as a moon itself (A2) has its model. Prints `marker -> moon ODF -> model` per install.
    #[test]
    fn every_moon_on_every_install_map_has_a_model() {
        use std::collections::BTreeMap;
        let installs = [
            (
                "FO4",
                "Star Trek Armada II Fleet Operations Roots",
                Some("Fleet Ops 4.0"),
            ),
            ("FO", "Star Trek Armada II Fleet Operations", None),
            ("DW", "Star Trek Armada II Dominion War", None),
            ("A2", "Star Trek Armada II", None),
        ];
        let mut checked = 0;
        let mut bad = Vec::new();
        for (label, dir, active) in installs {
            let root = sta_testkit::game_root(dir);
            // GOG's plain A2 folder has no `Data`: its loose files are the layer.
            let mounted = Vfs::mount_install(&root, active).ok().or_else(|| {
                let mut v = Vfs::default();
                (root.is_dir() && v.push_dir(label.into(), root.clone()).is_ok()).then_some(v)
            });
            let Some(vfs) = mounted else {
                eprintln!("{label}: skipped, not installed or does not mount");
                continue;
            };
            let (index, _) = OdfIndex::build(&vfs);
            let Ok((db, _)) = ContentDb::load(&vfs, &index) else {
                continue;
            };
            let mut seen: BTreeMap<String, usize> = BTreeMap::new();
            let mut direct: BTreeMap<String, usize> = BTreeMap::new();
            for path in vfs
                .list("bzn")
                .into_iter()
                .filter(|p| p.to_ascii_lowercase().ends_with(".bzn"))
            {
                let Some(Ok(data)) = vfs.read(&path) else {
                    continue;
                };
                let Ok(bzn) = sta_bzn::parse(&data) else {
                    continue;
                };
                for o in &bzn.objects {
                    let Some(def) = db.key(&o.odf).and_then(|k| db.unit(k)) else {
                        continue;
                    };
                    // A2 places its moons as the moon ODFs themselves: their own model is the moon.
                    if def.resource.is_some() && !o.odf.to_ascii_lowercase().starts_with("trigger_")
                    {
                        let found = sta_assets::find_model(&vfs, &def.model).map(|(p, _)| p);
                        if found.is_none() || def.model.to_ascii_lowercase().starts_with("trigger_")
                        {
                            bad.push(format!(
                                "{label} {path}: {} has no moon model ({})",
                                o.odf, def.model
                            ));
                        }
                        let n = direct
                            .entry(format!(
                                "{} -> {} ({})",
                                def.odf,
                                def.model,
                                found.unwrap_or_else(|| "MISSING".into())
                            ))
                            .or_default();
                        *n += 1;
                        checked += 1;
                        continue;
                    }
                    if !o.odf.to_ascii_lowercase().starts_with("trigger_")
                        || def.raw.raw("weapon1").is_none()
                    {
                        continue;
                    }
                    *seen.entry(o.odf.to_ascii_lowercase()).or_default() += 1;
                    checked += 1;
                    let moons = variants_of(&db, def, &mut |n, v| index.load(&vfs, n, v));
                    if moons.is_empty() {
                        bad.push(format!("{label} {path}: {} has no moon variants", o.odf));
                    }
                    for m in moons {
                        let m = db.unit(m).unwrap();
                        if sta_assets::find_model(&vfs, &m.model).is_none()
                            || m.model.to_ascii_lowercase().starts_with("trigger_")
                        {
                            bad.push(format!(
                                "{label} {path}: {} -> {} has no moon model ({})",
                                o.odf, m.odf, m.model
                            ));
                        }
                    }
                }
            }
            for (what, n) in &direct {
                eprintln!("{label}: {what} (x{n} on maps, placed as the moon itself)");
            }
            for (marker, n) in &seen {
                let def = db.unit(db.key(marker).unwrap()).unwrap();
                for m in variants_of(&db, def, &mut |n, v| index.load(&vfs, n, v)) {
                    let m = db.unit(m).unwrap();
                    let found = sta_assets::find_model(&vfs, &m.model)
                        .map(|(p, _)| p)
                        .unwrap_or_else(|| "MISSING".into());
                    eprintln!(
                        "{label}: {marker} (x{n} on maps) -> {} -> {} ({found})",
                        m.odf, m.model
                    );
                }
            }
        }
        if checked == 0 {
            eprintln!("no install with moon markers: nothing checked");
        }
        assert!(
            bad.is_empty(),
            "moons without a model:\n  {}",
            bad.join("\n  ")
        );
    }

    /// Install-gated: the FO4 `boobytrap` map's moon markers, resolved through
    /// [`MoonVariants::moon_for`] (the renderer's own path), each get a moon.
    #[test]
    fn boobytrap_markers_resolve_through_the_renderer_path() {
        let root = sta_testkit::game_root("Star Trek Armada II Fleet Operations Roots");
        let Ok(vfs) = Vfs::mount_install(&root, Some("Fleet Ops 4.0")) else {
            eprintln!("SKIP: FO4 not installed");
            return;
        };
        let (index, _) = OdfIndex::build(&vfs);
        let Ok((db, _)) = ContentDb::load(&vfs, &index) else { return };
        let data = vfs.read("bzn/boobytrap.bzn").expect("boobytrap").unwrap();
        let bzn = sta_bzn::parse(&data).unwrap();
        let mut moons = MoonVariants::default();
        let mut markers = std::collections::BTreeSet::new();
        for o in &bzn.objects {
            if !o.odf.to_ascii_lowercase().starts_with("trigger_") {
                continue;
            }
            let def = db.key(&o.odf).and_then(|k| db.unit(k)).unwrap_or_else(|| panic!("{} undefined", o.odf));
            for seed in 0..4 {
                let moon = moons.moon_for(&vfs, &db, def, seed);
                eprintln!("{} seed {seed} -> {:?}", o.odf, moon.map(|m| (&m.odf, &m.model, m.resource)));
                // Other triggers (`trigger_blocking`) swap for nothing: not moons.
                let Some(moon) = moon else { continue };
                markers.insert(o.odf.to_ascii_lowercase());
                // A resource: the renderers give such a root a click radius (not shown as craft).
                assert!(moon.resource.is_some(), "{} is not a resource node", moon.odf);
                assert!(sta_assets::find_model(&vfs, &moon.model).is_some(), "{}: model {}", moon.odf, moon.model);
            }
        }
        // Both of FO4's moon markers on this map (dilithium and tritanium) get their moons.
        assert!(markers.contains("trigger_dilithium") && markers.contains("trigger_tritanium"), "{markers:?}");
    }
}
