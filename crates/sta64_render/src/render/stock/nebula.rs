//! Stock nebulae: the games' own cloud sprites (the nebula ODF's SOD of billboard
//! puffs, see `render::nebula::NebulaBoards`), not the volumetric march.

use crate::render::profile::{Effect, ProfileEffects, RenderProfile};
use bevy::prelude::*;
use sta_surface::nebula::NebulaRecipe;

/// Both representations belong to the map root, so replacing the map removes them together.
#[derive(Component)]
pub struct MapNebulae {
    pub gas: Vec<(NebulaRecipe, f32, Vec<[f32; 3]>)>,
    /// Per class of `gas`, the map region (index into `MapDef::regions`) of each centre, if found.
    pub gas_regions: Vec<Vec<Option<u32>>>,
    pub boards: Vec<Entity>,
    pub fields: Vec<Entity>,
    pub volumetric: bool,
}

/// What draws one of the map's nebulae (its billboard entity, its glow light): `MapDef::regions` index.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct MapRegion(pub u32);

/// What the pointer finds a nebula by and what its tooltip says: on the entity that draws a map nebula, and on a
/// nebula made in the match.
#[derive(Component, Clone, Debug)]
pub struct NebulaPick {
    /// The model's box.
    pub bounds: crate::render::overlays::ModelBounds,
    /// The class's `unitName`, else its class label.
    pub class_name: String,
    /// The class's `tooltip` and `verboseTooltip` keys.
    pub tooltip: Option<String>,
    pub verbose: Option<String>,
}

impl NebulaPick {
    pub fn new(def: &sta_content::UnitDef, bounds: crate::render::overlays::ModelBounds) -> Self {
        let key = |k: &str| def.raw.quoted(k).map(str::trim).filter(|v| !v.is_empty()).map(str::to_owned);
        Self {
            bounds,
            class_name: crate::shared::craft_names::unit_name(def).unwrap_or(&def.class.0).to_owned(),
            tooltip: key("tooltip"),
            verbose: key("verboseTooltip"),
        }
    }
}

/// The map region of a nebula or asteroid-field object (`kind`) at `(x, z)` (game space) of class `odf`:
/// the first of `regions` not yet `taken` of that kind and class standing there (both come from the one
/// map object).
pub fn match_region(regions: &[sta_content::Region], taken: &mut [bool], kind: sta_content::RegionKind, odf: &str, x: f32, z: f32) -> Option<u32> {
    let i = regions.iter().enumerate().position(|(i, r)| {
        !taken[i] && r.kind == kind && r.odf.eq_ignore_ascii_case(odf)
            && matches!(r.shape, sta_content::RegionShape::Sphere { centre, .. } if (centre.x.to_f32() - x).abs() < 2.0 && (centre.z.to_f32() - z).abs() < 2.0)
    })?;
    taken[i] = true;
    u32::try_from(i).ok()
}

/// The nebulae a mission moved or removed (#1485; the sim's `WorldView::region_rows`): a removed one is
/// no longer drawn (its billboards and light despawn, its gas centre leaves the class field), a moved one
/// is drawn at its new place. The effect is the sim's, and may stay where nothing is drawn.
#[allow(clippy::too_many_arguments)]
pub fn follow_regions(
    mut commands: Commands,
    link: Option<Res<crate::sim_link::SimLink>>,
    mut applied: Local<Vec<(u32, sta_sim::RegionState)>>,
    mut drawn: Query<(Entity, &MapRegion, &mut Transform)>,
    mut maps: Query<(Entity, &mut MapNebulae)>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<crate::render::nebula::NebulaMaterial>>,
    mut images: ResMut<Assets<Image>>,
    noise: Res<crate::render::nebula::NoiseVolume>,
) {
    let Some(link) = link else { return };
    let rows = &link.curr().region_rows;
    if *rows == *applied {
        return;
    }
    let changed: Vec<(u32, sta_sim::RegionState)> = rows.iter().filter(|r| !applied.contains(r)).copied().collect();
    *applied = rows.clone();
    let bevy = |v: sta_core::Vec3| Vec3::new(v.x.to_f32(), v.y.to_f32(), -v.z.to_f32());
    let mut gone = Vec::new();
    for (entity, region, mut tf) in &mut drawn {
        let Some((_, state)) = changed.iter().find(|(i, _)| *i == region.0) else { continue };
        if state.removed {
            commands.entity(entity).despawn();
            gone.push(entity);
        } else {
            tf.translation = bevy(state.drawn);
        }
    }
    for (root, mut map) in &mut maps {
        map.boards.retain(|e| !gone.contains(e));
        let map = &mut *map;
        for class in 0..map.gas.len() {
            let (centres, regions) = (&mut map.gas[class].2, &mut map.gas_regions[class]);
            let mut touched = false;
            for &(index, state) in &changed {
                let Some(at) = regions.iter().position(|r| *r == Some(index)) else { continue };
                touched = true;
                if state.removed {
                    centres.remove(at);
                    regions.remove(at);
                } else {
                    centres[at] = bevy(state.drawn).to_array();
                }
            }
            // A built class field is made again from its centres.
            if touched && let Some(&field) = map.fields.get(class) {
                commands.entity(field).despawn();
                let (recipe, radius, pos) = &map.gas[class];
                // A class with no nebula left keeps an empty stand-in, so the fields stay one per class.
                let made = if pos.is_empty() {
                    commands.spawn((Transform::default(), ChildOf(root))).id()
                } else {
                    crate::render::nebula::spawn_field(&mut commands, &mut meshes, &mut materials, &mut images, &noise, recipe.clone(), *radius, pos, root)
                };
                commands.entity(made).insert(if map.volumetric { Visibility::Inherited } else { Visibility::Hidden });
                map.fields[class] = made;
            }
        }
    }
}

/// Switch only map visuals. The simulation and the selectable object entities stay put.
#[allow(clippy::too_many_arguments)]
pub fn switch(
    mut commands: Commands,
    profile: Option<Res<RenderProfile>>,
    effects: Option<Res<ProfileEffects>>,
    mut maps: Query<(Entity, &mut MapNebulae)>,
    mut visibility: Query<&mut Visibility>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<crate::render::nebula::NebulaMaterial>>,
    mut images: ResMut<Assets<Image>>,
    noise: Res<crate::render::nebula::NoiseVolume>,
) {
    let want = volumetric(profile.as_deref(), effects.as_deref());
    for (root, mut map) in &mut maps {
        if map.volumetric == want { continue; }
        for &entity in &map.boards {
            if let Ok(mut vis) = visibility.get_mut(entity) {
                *vis = if want { Visibility::Hidden } else { Visibility::Inherited };
            }
        }
        if want && map.fields.is_empty() {
            // No field assets are built for an initially Stock map until requested.
            let fields: Vec<_> = map.gas.iter().map(|(recipe, radius, pos)| {
                crate::render::nebula::spawn_field(&mut commands, &mut meshes, &mut materials, &mut images, &noise, recipe.clone(), *radius, pos, root)
            }).collect();
            map.fields.extend(fields);
        }
        for &entity in &map.fields {
            commands.entity(entity).insert(if want { Visibility::Inherited } else { Visibility::Hidden });
        }
        map.volumetric = want;
    }
}

/// Whether a nebula class with a gas recipe is drawn as volumetric gas. True only for
/// the Refit implementation of the scenery effect; Stock draws the class's own
/// billboard model. With no profile resource (tests), the Refit look as before.
pub fn volumetric(profile: Option<&RenderProfile>, effects: Option<&ProfileEffects>) -> bool {
    match (profile, effects) {
        (Some(p), Some(e)) => e.implementation(*p, Effect::Scenery) == RenderProfile::Refit,
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stock_draws_billboards_refit_draws_gas() {
        let mut fx = ProfileEffects::default();
        fx.register_stock(Effect::Scenery);
        assert!(!volumetric(Some(&RenderProfile::Stock), Some(&fx)));
        assert!(volumetric(Some(&RenderProfile::Refit), Some(&fx)));
        assert!(volumetric(Some(&RenderProfile::Stock), Some(&ProfileEffects::default())));
        assert!(volumetric(None, None));
    }

    #[test]
    fn live_map_switch_keeps_one_field_and_cleans_up_with_root() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(RenderProfile::Stock)
            .insert_resource(Assets::<Mesh>::default())
            .insert_resource(Assets::<Image>::default())
            .insert_resource(Assets::<crate::render::nebula::NebulaMaterial>::default())
            .insert_resource(crate::render::nebula::NoiseVolume::default())
            .add_systems(Update, switch);
        let mut effects = ProfileEffects::default();
        effects.register_stock(Effect::Scenery);
        app.insert_resource(effects);
        let root = app.world_mut().spawn((Transform::default(), Visibility::Inherited)).id();
        let board = app.world_mut().spawn((Transform::default(), Visibility::Inherited, ChildOf(root))).id();
        app.world_mut().entity_mut(root).insert(MapNebulae {
            gas: vec![(NebulaRecipe::parse(include_str!("../../../../sta_surface/nebulae/latinum.ini")), 100.0, vec![[0.0, 0.0, 0.0]])],
            gas_regions: vec![vec![None]],
            boards: vec![board], fields: Vec::new(), volumetric: false,
        });
        let fallback = app.world_mut().spawn((Transform::default(), Visibility::Inherited)).id();
        let fallback_board = app.world_mut().spawn((Transform::default(), Visibility::Inherited, ChildOf(fallback))).id();
        app.world_mut().entity_mut(fallback).insert(MapNebulae { gas: Vec::new(), gas_regions: Vec::new(), boards: Vec::new(), fields: Vec::new(), volumetric: false });
        app.update();
        assert!(app.world().get::<MapNebulae>(root).unwrap().fields.is_empty());
        assert_eq!(app.world().get::<Visibility>(board), Some(&Visibility::Inherited));
        *app.world_mut().resource_mut::<RenderProfile>() = RenderProfile::Refit;
        app.update();
        let field = app.world().get::<MapNebulae>(root).unwrap().fields[0];
        assert_eq!(app.world().get::<Visibility>(board), Some(&Visibility::Hidden));
        assert_eq!(app.world().get::<Visibility>(field), Some(&Visibility::Inherited));
        assert!(app.world().get::<MapNebulae>(fallback).unwrap().fields.is_empty());
        assert_eq!(app.world().get::<Visibility>(fallback_board), Some(&Visibility::Inherited));
        *app.world_mut().resource_mut::<RenderProfile>() = RenderProfile::Stock;
        app.update();
        assert_eq!(app.world().get::<Visibility>(board), Some(&Visibility::Inherited));
        assert_eq!(app.world().get::<Visibility>(field), Some(&Visibility::Hidden));
        *app.world_mut().resource_mut::<RenderProfile>() = RenderProfile::Refit;
        app.update();
        assert_eq!(app.world().get::<MapNebulae>(root).unwrap().fields, vec![field]);
        app.world_mut().entity_mut(root).despawn();
        app.update();
        assert!(app.world().get_entity(field).is_err());
        assert!(app.world().get_entity(board).is_err());
    }

    struct Frozen(std::sync::Arc<sta_sim::WorldView>);

    impl sta_sim::WorldSource for Frozen {
        sta_sim::stateless_source!();
        fn step(&mut self, _: &[sta_sim::command::Command]) -> sta_sim::TickOutput {
            sta_sim::TickOutput { view: self.0.clone(), events: vec![] }
        }

        fn view(&self) -> std::sync::Arc<sta_sim::WorldView> {
            self.0.clone()
        }
    }

    fn link(rows: Vec<(u32, sta_sim::RegionState)>) -> crate::sim_link::SimLink {
        let view = std::sync::Arc::new(sta_sim::WorldView { region_rows: rows, ..Default::default() });
        crate::sim_link::SimLink::new(Box::new(Frozen(view)), Box::new(sta_sim::command::LocalRouter::new()), sta_sim::PlayerId(0))
    }

    /// #1485: each nebula object finds its own map region, by class and place.
    #[test]
    fn a_nebula_object_finds_its_region() {
        use sta_content::{Region, RegionKind, RegionShape};
        use sta_core::{Fixed, Vec3 as V};
        let at = |x: i32, z: i32| RegionShape::Sphere { centre: V { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::from_int(z) }, radius: Fixed::from_int(100) };
        let regions = vec![
            Region { kind: RegionKind::AsteroidField, odf: "red".into(), shape: at(10, 20) },
            Region { kind: RegionKind::Nebula, odf: "red".into(), shape: at(10, 20) },
            Region { kind: RegionKind::Nebula, odf: "red".into(), shape: at(10, 20) },
            Region { kind: RegionKind::Nebula, odf: "blue".into(), shape: at(500, 20) },
        ];
        let mut taken = vec![false; regions.len()];
        assert_eq!(match_region(&regions, &mut taken, RegionKind::Nebula, "RED", 10.5, 19.5), Some(1));
        assert_eq!(match_region(&regions, &mut taken, RegionKind::Nebula, "red", 10.0, 20.0), Some(2), "a second object at the same place takes the next");
        assert_eq!(match_region(&regions, &mut taken, RegionKind::Nebula, "red", 10.0, 20.0), None);
        assert_eq!(match_region(&regions, &mut taken, RegionKind::Nebula, "blue", 10.0, 20.0), None, "not there");
        assert_eq!(match_region(&regions, &mut taken, RegionKind::AsteroidField, "red", 10.0, 20.0), Some(0), "an asteroid field by its kind");
    }

    /// #1485: a removed nebula is no longer drawn, a moved one is drawn at its new place.
    #[test]
    fn removed_and_moved_nebulae_follow_the_view() {
        use sta_core::{Fixed, Vec3 as V};
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(Assets::<Mesh>::default())
            .insert_resource(Assets::<Image>::default())
            .insert_resource(Assets::<crate::render::nebula::NebulaMaterial>::default())
            .insert_resource(crate::render::nebula::NoiseVolume::default())
            .insert_resource(link(Vec::new()))
            .add_systems(Update, follow_regions);
        let root = app.world_mut().spawn((Transform::default(), Visibility::Inherited)).id();
        let board = |app: &mut App, r: u32, x: f32| app.world_mut().spawn((Transform::from_xyz(x, 0.0, 0.0), Visibility::Inherited, ChildOf(root), MapRegion(r))).id();
        let (gone, moved, kept) = (board(&mut app, 0, 0.0), board(&mut app, 1, 100.0), board(&mut app, 2, 200.0));
        app.world_mut().entity_mut(root).insert(MapNebulae {
            gas: vec![(NebulaRecipe::parse(include_str!("../../../../sta_surface/nebulae/latinum.ini")), 100.0, vec![[0.0; 3], [100.0, 0.0, 0.0], [200.0, 0.0, 0.0]])],
            gas_regions: vec![vec![Some(0), Some(1), Some(2)]],
            boards: vec![gone, moved, kept],
            fields: Vec::new(),
            volumetric: false,
        });
        app.update();
        assert!(app.world().get_entity(gone).is_ok(), "nothing changed yet");
        let to = V { x: Fixed::from_int(500), y: Fixed::from_int(5), z: Fixed::from_int(700) };
        app.insert_resource(link(vec![
            (0, sta_sim::RegionState { removed: true, drawn: V::ZERO }),
            (1, sta_sim::RegionState { removed: false, drawn: to }),
        ]));
        app.update();
        assert!(app.world().get_entity(gone).is_err(), "the removed nebula's billboards are gone");
        assert_eq!(app.world().get::<Transform>(moved).unwrap().translation, Vec3::new(500.0, 5.0, -700.0));
        assert_eq!(app.world().get::<Transform>(kept).unwrap().translation, Vec3::new(200.0, 0.0, 0.0));
        let map = app.world().get::<MapNebulae>(root).unwrap();
        assert_eq!(map.boards, vec![moved, kept]);
        assert_eq!(map.gas[0].2, vec![[500.0, 5.0, -700.0], [200.0, 0.0, 0.0]]);
        assert_eq!(map.gas_regions[0], vec![Some(1), Some(2)]);
    }
}
