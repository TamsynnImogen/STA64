//! A commando team after its hit (sweep M3), every profile.
//!
//! The rules and their grades (read from the executables, static; Armada I and the Armada II family alike):
//!
//! - **What.** When a commando team (ordnance class `klingoncommandoteam`) hits, its `shotGeometry` model rests for
//!   `stayDuration` seconds, then falls away for `fallDuration` seconds and is gone
//!   ([`sta_content::CommandoFall`]). A team whose two times are 0, or that names no model, draws nothing after the hit;
//!   Fleet Operations data sets none of the four keys, so its teams draw nothing.
//! - **Where.** It rests in space where the hit took it, whatever the target does meanwhile. As the fall begins it is set
//!   to the place and facing it had relative to the target at the hit, on the target as it lies then, and falls from
//!   there, no longer moved with the target. With the target gone it falls from where it rests. The place of the hit is
//!   the end of the team's flight as it was drawn ([`super::stock_shots::ShotEnds`]): the raised shield, else the node
//!   it was aimed at. A team whose flight was not drawn as its model takes the target's selection sphere on the side of
//!   the shooter.
//! - **The fall.** Straight down in world space, `fallRate` units a second. Each game update turns it by `rotationRate`
//!   more than the last one did. The original's update is a drawn frame, so its tumble follows the frame rate; STA64
//!   takes its sim tick, so that it is the same on every machine (docs/DIFFERENCES.md).
//! - **Shown** while the target is, and on when the target is gone (STA64's own).

use bevy::prelude::*;
use sta_content::{CommandoFall, CommandoPhase, WeaponDef};
use sta_sim::{EntityId, SimEvent, TICK_HZ};

use super::a1::OrdnanceModel;
use super::stock_shots::ShotEnds;
use super::weapons::point;
use crate::app::GameSet;
use crate::clock::AnimClock;
use crate::render::units::SelectRadius;
use crate::sim_link::{ContentRes, SimEntities, SimLink, SimMsg};

/// One commando team's model after its hit.
#[derive(Component, Debug, Clone, Copy)]
pub struct CommandoFx {
    pub fall: CommandoFall,
    pub target: EntityId,
    /// Its place and facing at the hit, in the target root's own space.
    pub on_target: Transform,
    /// Game time of the hit, seconds.
    pub born: f64,
    /// Where its fall began (world), once falling.
    pub left: Option<Transform>,
}

/// The model a commando team's hit leaves on its target: its `shotGeometry` (file stem, lower case), when the
/// ordnance stays or falls for any time.
pub fn team_model(def: &WeaponDef) -> Option<(String, CommandoFall)> {
    let fall = def.look.commando_fall?;
    if fall.stay <= 0.0 && fall.fall <= 0.0 {
        return None;
    }
    let name = def.look.geometry.as_deref()?.trim().to_ascii_lowercase();
    let stem = name.strip_suffix(".sod").unwrap_or(&name).to_owned();
    (!stem.is_empty()).then_some((stem, fall))
}

/// Where a falling team is: `left` lowered by `drop` along world down and pitched by `pitch` about its own side axis.
pub fn falling(left: Transform, drop: f32, pitch: f32) -> Transform {
    Transform {
        translation: left.translation - Vec3::Y * drop,
        rotation: left.rotation * Quat::from_rotation_x(pitch),
        scale: left.scale,
    }
}

/// Where a team whose flight was not drawn as its model rests (world): on the target's selection sphere toward `shooter`
/// (else ahead of the target), facing the target's centre.
pub fn on_sphere(root: &Transform, radius: f32, shooter: Option<Vec3>) -> Transform {
    let dir = shooter.and_then(|s| (s - root.translation).try_normalize()).unwrap_or(root.rotation * Vec3::NEG_Z);
    facing(root.translation + dir * radius, -dir)
}

/// A team at `at` with its front along `course`.
fn facing(at: Vec3, course: Vec3) -> Transform {
    Transform { translation: at, rotation: super::stock_shots::model_facing(course, Quat::IDENTITY), scale: Vec3::ONE }
}

/// `world` in the space of `root`.
fn relative(root: &Transform, world: &Transform) -> Transform {
    Transform::from_matrix((root.compute_affine().inverse() * world.compute_affine()).into())
}

/// Shown while the target's root is, and when there is none.
fn shown(root: Option<&Visibility>) -> Visibility {
    if root == Some(&Visibility::Hidden) { Visibility::Hidden } else { Visibility::Inherited }
}

/// The drawn roots of the units.
type Roots<'w, 's> = Query<'w, 's, (&'static Transform, &'static Visibility, Option<&'static SelectRadius>), Without<CommandoFx>>;

#[allow(clippy::too_many_arguments)]
fn spawn(
    mut commands: Commands,
    mut msgs: MessageReader<SimMsg>,
    link: Res<SimLink>,
    content: Res<ContentRes>,
    clock: Res<AnimClock>,
    ents: Option<Res<SimEntities>>,
    ends: Option<Res<ShotEnds>>,
    roots: Roots,
) {
    for SimMsg(ev) in msgs.read() {
        let SimEvent::Hit { target, by, weapon, .. } = ev else { continue };
        let Some((name, fall)) = content.0.weapon(*weapon).and_then(team_model) else { continue };
        let Some(&root) = ents.as_deref().and_then(|e| e.0.get(target)) else { continue };
        let Ok((tf, vis, radius)) = roots.get(root) else { continue };
        let end = ends.as_deref().and_then(|e| e.of(*by, *weapon, *target)).and_then(|end| Some(facing(end.at?, end.course)));
        let at = end.unwrap_or_else(|| on_sphere(tf, radius.map_or(0.0, |r| r.0), point(&link, *by, clock.alpha())));
        commands.spawn((
            Name::new("commando team"),
            crate::shared::match_markers::MatchEntity,
            CommandoFx { fall, target: *target, on_target: relative(tf, &at), born: clock.now(), left: None },
            OrdnanceModel { name, field: None },
            at,
            shown(Some(vis)),
        ));
    }
}

fn update(
    mut commands: Commands,
    clock: Res<AnimClock>,
    ents: Option<Res<SimEntities>>,
    roots: Roots,
    mut q: Query<(Entity, &mut CommandoFx, &mut Transform, &mut Visibility)>,
) {
    let now = clock.now();
    for (e, mut fx, mut tf, mut vis) in &mut q {
        let root = ents.as_deref().and_then(|e| e.0.get(&fx.target)).and_then(|&root| roots.get(root).ok());
        vis.set_if_neq(shown(root.map(|r| r.1)));
        match fx.fall.phase((now - fx.born).max(0.0) as f32, TICK_HZ as f32) {
            CommandoPhase::Stay => {}
            CommandoPhase::Fall { drop, pitch } => {
                let from = fx.left.unwrap_or_else(|| root.map_or(*tf, |(root, ..)| root.mul_transform(fx.on_target)));
                fx.left = Some(from);
                tf.set_if_neq(falling(from, drop, pitch));
            }
            CommandoPhase::Done => commands.entity(e).try_despawn(),
        }
    }
}

pub struct CommandoFallPlugin;

impl Plugin for CommandoFallPlugin {
    fn build(&self, app: &mut App) {
        // The models are `MatchEntity`s: the match's end takes them.
        app.add_message::<SimMsg>().add_systems(
            Update,
            (spawn, update)
                .chain()
                .after(super::stock_shots::update_shots)
                .in_set(GameSet::Interpolate)
                .distributive_run_if(resource_exists::<SimLink>)
                .distributive_run_if(resource_exists::<ContentRes>),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sta_content::{ShotLook, WeaponKind};

    fn team(fall: Option<CommandoFall>, geometry: Option<&str>) -> WeaponDef {
        let mut w = WeaponDef::new("team", "klingoncommandoteam", WeaponKind::Projectile);
        w.look = ShotLook { commando_fall: fall, geometry: geometry.map(Into::into), ..default() };
        w
    }

    /// Sweep M3: a team that stays or falls leaves its model; one with no times, no model or no fall keys does not.
    #[test]
    fn a_team_leaves_its_model_only_when_it_stays_or_falls() {
        let fall = CommandoFall { stay: 5.0, fall: 5.0, fall_rate: 15.0, rotation_rate: 0.1 };
        assert_eq!(team_model(&team(Some(fall), Some("Team.SOD"))), Some(("team".into(), fall)));
        assert_eq!(team_model(&team(Some(CommandoFall { stay: 0.0, fall: 1.0, ..fall }), Some("team"))).map(|m| m.0), Some("team".into()));
        assert_eq!(team_model(&team(Some(CommandoFall::default()), Some("team"))), None);
        assert_eq!(team_model(&team(Some(fall), None)), None);
        assert_eq!(team_model(&team(None, Some("team"))), None);
    }

    /// Sweep M3: the fall goes straight down in world space and turns the pitch about the team's own side axis.
    #[test]
    fn a_falling_team_drops_along_world_down_and_pitches() {
        let left = Transform::from_xyz(10.0, 50.0, -3.0).looking_to(Vec3::X, Vec3::Y);
        let f = falling(left, 20.0, -0.5);
        assert!((f.translation - Vec3::new(10.0, 30.0, -3.0)).length() < 1e-4);
        // The forward axis keeps its side axis and tilts by the pitch.
        assert!((f.rotation * Vec3::X).abs_diff_eq(left.rotation * Vec3::X, 1e-5));
        assert!(((left.rotation * Vec3::NEG_Z).angle_between(f.rotation * Vec3::NEG_Z) - 0.5).abs() < 1e-4);
    }

    /// A team whose flight was not drawn rests on the selection sphere toward the shooter, and its place on a scaled
    /// root comes back at world size.
    #[test]
    fn a_team_rests_on_the_target_toward_the_shooter() {
        let root = Transform::from_xyz(100.0, 0.0, 0.0).with_scale(Vec3::splat(2.0));
        let at = on_sphere(&root, 30.0, Some(Vec3::new(100.0, 0.0, 500.0)));
        let world = root.mul_transform(relative(&root, &at));
        for world in [at, world] {
            assert!((world.translation - Vec3::new(100.0, 0.0, 30.0)).length() < 1e-3, "{world:?}");
            assert!(world.scale.abs_diff_eq(Vec3::ONE, 1e-4));
            assert!((world.rotation * Vec3::NEG_Z).abs_diff_eq(Vec3::NEG_Z, 1e-4));
        }
    }

    /// The team rests in space while its target flies on, then falls from its place on the target; with the target gone
    /// it falls from where it rests.
    #[test]
    fn a_team_rests_where_it_hit_and_falls_from_its_target() {
        for gone in [false, true] {
            let mut app = App::new();
            app.init_resource::<AnimClock>().init_resource::<SimEntities>().add_systems(Update, update);
            let target = EntityId(7);
            let root = app.world_mut().spawn((Transform::from_xyz(0.0, 0.0, 0.0), Visibility::Inherited)).id();
            app.world_mut().resource_mut::<SimEntities>().0.insert(target, root);
            let at = facing(Vec3::new(0.0, 0.0, 20.0), Vec3::NEG_Z);
            let born = app.world().resource::<AnimClock>().now();
            let fall = |stay| CommandoFall { stay, fall: 1000.0, fall_rate: 10.0, rotation_rate: 0.0 };
            let fx = CommandoFx { fall: fall(1000.0), target, on_target: relative(&Transform::IDENTITY, &at), born, left: None };
            let team = app.world_mut().spawn((fx, at, Visibility::Inherited)).id();
            let place = |app: &App| app.world().get::<Transform>(team).unwrap().translation;
            app.world_mut().get_mut::<Transform>(root).unwrap().translation = Vec3::new(300.0, 0.0, 0.0);
            app.update();
            assert_eq!(place(&app), at.translation, "left behind by its target");
            *app.world_mut().get_mut::<Visibility>(root).unwrap() = Visibility::Hidden;
            app.update();
            assert_eq!(app.world().get::<Visibility>(team), Some(&Visibility::Hidden), "hidden with its target");
            *app.world_mut().get_mut::<Visibility>(root).unwrap() = Visibility::Inherited;
            if gone {
                app.world_mut().despawn(root);
            }
            app.world_mut().get_mut::<CommandoFx>(team).unwrap().fall = fall(0.0);
            app.update();
            let from = if gone { at.translation } else { at.translation + Vec3::X * 300.0 };
            assert!((place(&app) - from).length() < 1e-3, "{gone}: {:?}", place(&app));
            assert_eq!(app.world().get::<Visibility>(team), Some(&Visibility::Inherited));
            // Once it falls, the target no longer moves it.
            if let Some(mut tf) = app.world_mut().get_mut::<Transform>(root) {
                tf.translation.x = 900.0;
            }
            app.update();
            assert!((place(&app) - from).length() < 1e-3);
        }
    }
}
