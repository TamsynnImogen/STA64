//! A commando team after its hit (sweep M3), every profile.
//!
//! The rules and their grades (read from the executables, static; Armada I and the Armada II family alike):
//!
//! - **What.** When a commando team (ordnance class `klingoncommandoteam`) hits, its `shotGeometry` model stays on the
//!   target, moved with it, for `stayDuration` seconds, then falls away for `fallDuration` seconds and is gone
//!   ([`sta_content::CommandoFall`]). A team whose two times are 0, or that names no model, draws nothing after the hit.
//!   Fleet Operations data sets none of the four keys: its teams draw nothing (INTERIM, bench question on #1772).
//! - **The fall.** Straight down in world space, `fallRate` units a second; the pitch turns by `rotationRate` once per
//!   game update, not scaled by the time step. STA64 takes its sim tick as the update (INTERIM, bench question).
//! - **Where.** The original keeps the place and facing the team had relative to the target when it hit. The sim's
//!   team hits the target's centre, so STA64 puts it on the target's selection sphere on the side of the shooter,
//!   facing the target (INTERIM). It follows the target and is drawn while the target is; a target that goes during
//!   the stay takes the team with it, a team already falling falls on.
//! - **In flight** the team is still the generic bolt (`weapons.rs`), not its model.

use bevy::prelude::*;
use sta_content::{CommandoFall, CommandoPhase, WeaponDef};
use sta_sim::{SimEvent, TICK_HZ};

use super::a1::OrdnanceModel;
use super::weapons::point;
use crate::app::GameSet;
use crate::clock::AnimClock;
use crate::render::units::SelectRadius;
use crate::sim_link::{ContentRes, SimEntities, SimLink, SimMsg};

/// One commando team's model after its hit.
#[derive(Component, Debug, Clone, Copy)]
pub struct CommandoFx {
    pub fall: CommandoFall,
    /// Game time of the hit, seconds.
    pub born: f64,
    /// Where it left the target (world), once falling.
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

/// The team's place on its target, in the target root's own space: on the selection sphere toward `shooter` (else
/// ahead of the target), facing the target's centre, at world size whatever the root's scale.
pub fn on_target(root: &Transform, radius: f32, shooter: Option<Vec3>) -> Transform {
    let dir = shooter.and_then(|s| (s - root.translation).try_normalize()).unwrap_or(root.rotation * Vec3::NEG_Z);
    let up = if dir.dot(Vec3::Y).abs() > 0.999 { Vec3::X } else { Vec3::Y };
    let world = Transform::from_translation(root.translation + dir * radius).looking_to(-dir, up);
    Transform::from_matrix((root.compute_affine().inverse() * world.compute_affine()).into())
}

#[allow(clippy::too_many_arguments)]
fn spawn(
    mut commands: Commands,
    mut msgs: MessageReader<SimMsg>,
    link: Res<SimLink>,
    content: Res<ContentRes>,
    clock: Res<AnimClock>,
    ents: Option<Res<SimEntities>>,
    roots: Query<(&Transform, Option<&SelectRadius>), Without<CommandoFx>>,
) {
    for SimMsg(ev) in msgs.read() {
        let SimEvent::Hit { target, by, weapon, .. } = ev else { continue };
        let Some((name, fall)) = content.0.weapon(*weapon).and_then(team_model) else { continue };
        let Some(&root) = ents.as_deref().and_then(|e| e.0.get(target)) else { continue };
        let Ok((tf, radius)) = roots.get(root) else { continue };
        let local = on_target(tf, radius.map_or(0.0, |r| r.0), point(&link, *by, clock.alpha()));
        commands.spawn((
            Name::new("commando team"),
            crate::shared::match_markers::MatchEntity,
            CommandoFx { fall, born: clock.now(), left: None },
            OrdnanceModel { name, field: None },
            local,
            Visibility::Inherited,
            ChildOf(root),
        ));
    }
}

fn update(
    mut commands: Commands,
    clock: Res<AnimClock>,
    parents: Query<&GlobalTransform, Without<CommandoFx>>,
    mut q: Query<(Entity, &mut CommandoFx, &mut Transform, Option<&ChildOf>)>,
) {
    let now = clock.now();
    for (e, mut fx, mut tf, parent) in &mut q {
        match fx.fall.phase((now - fx.born).max(0.0) as f32, TICK_HZ as f32) {
            CommandoPhase::Stay => {}
            CommandoPhase::Fall { drop, pitch } => {
                let left = match fx.left {
                    Some(left) => left,
                    None => {
                        // Leaves the target where it is now, in world space.
                        let world = parent.and_then(|p| parents.get(p.parent()).ok()).map_or(*tf, |g| g.mul_transform(*tf).compute_transform());
                        // The target may be gone in the same frame, and this with it.
                        commands.entity(e).try_remove::<ChildOf>();
                        fx.left = Some(world);
                        world
                    }
                };
                let next = falling(left, drop, pitch);
                if *tf != next {
                    *tf = next;
                }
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

    /// Sweep M3: the team sits on the selection sphere toward the shooter, at world size on a scaled root.
    #[test]
    fn a_team_sits_on_the_target_toward_the_shooter() {
        let root = Transform::from_xyz(100.0, 0.0, 0.0).with_scale(Vec3::splat(2.0));
        let local = on_target(&root, 30.0, Some(Vec3::new(100.0, 0.0, 500.0)));
        let world = root.mul_transform(local);
        assert!((world.translation - Vec3::new(100.0, 0.0, 30.0)).length() < 1e-3, "{world:?}");
        assert!(world.scale.abs_diff_eq(Vec3::ONE, 1e-4));
        assert!((world.rotation * Vec3::NEG_Z).abs_diff_eq(Vec3::NEG_Z, 1e-4));
    }
}
