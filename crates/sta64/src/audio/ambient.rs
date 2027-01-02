//! Ambient loops: an object's `ambientSound` (every engine).
//!
//! The engines keep one looping 3D sound per `ambientSound` file name (compared without case), shared by every object
//! that names it. Its maximum distance is the largest over those objects of `audio.odf`'s `maximumDistance3D` times
//! the object's `ambientMaximumFactor` (1.0 when absent; Armada I has no factors). Each frame the objects inside the
//! square of that half-side around the listener on the map plane count: the loop sits at the nearest of them (by
//! centre), and its level is the square root of the sum over them of `min(1, (m / d)^2)`, `m` being
//! `minimumDistance3D` times that object's `ambientMinimumFactor` and `d` its distance, capped at the maximum distance
//! over the nearest object's distance. The listener's motion shifts the loop's pitch, its object's own motion does not
//! (measured in Roots). So one object fades as `m / d` and several add up in power (read from the
//! executables, static; the Fleet Operations hooks keep these routines and only swap the sound system). Not measured
//! on the running original. Map objects the simulation holds no unit for count like the units ([`AmbientSound`]).

use std::collections::HashMap;

use bevy::prelude::*;
use sta_assets::audio::AudioParams;

use super::mixer::{DistanceModel, Fade, listener_height, place};
use super::{Mixer, Resolver};
use crate::app::GameSet;
use crate::sim_link::{Bus, ContentRes, SimLink};

/// Loop tags start here, apart from the mission scripts' message ids.
const TAG_BASE: u32 = 0xA000_0000;

/// One object that carries an ambient sound.
#[derive(Debug, Clone, PartialEq)]
pub struct AmbientSource<'a> {
    pub name: &'a str,
    pub at: [f32; 3],
    /// `ambientMinimumFactor`, `ambientMaximumFactor`.
    pub factors: [f32; 2],
}

/// The ambient sound of a map object the simulation does not hold as a unit (a nebula, an asteroid field, scenery), on an
/// entity where that object stands.
#[derive(Component, Debug, Clone, PartialEq)]
pub struct AmbientSound {
    pub name: String,
    /// `ambientMinimumFactor`, `ambientMaximumFactor`.
    pub factors: [f32; 2],
}

impl AmbientSound {
    /// The ambient sound `def` names, if any.
    pub fn of(def: &sta_content::UnitDef) -> Option<Self> {
        let name = def.sounds.ambient.as_deref().map(str::trim).filter(|n| !n.is_empty())?.to_owned();
        Some(Self { name, factors: def.sounds.ambient_factors.map(|f| f.map_or(1.0, |f| f.to_f32())) })
    }
}

/// How one ambient loop sounds this frame.
#[derive(Debug, Clone, PartialEq)]
pub struct AmbientMix {
    /// The file name as the first object gave it.
    pub name: String,
    pub gain: f32,
    pub pan: f32,
    /// Where the loop sits, the nearest object's place; `None` with no object in reach.
    pub at: Option<[f32; 3]>,
}

/// The level of a loop in Evolution and Roots, whose sound system fades by the square ([`Fade::Square`]): the hook hands
/// it, as the minimum distance, the camera's distance to the nearest object times the root of the summed power, taken from the
/// lowered listener, capped at the maximum (read from the hook, static).
fn square_gain(camera_distance: f32, ear_distance: f32, power: f32, max: f32) -> f32 {
    DistanceModel { min: (camera_distance * power.sqrt()).min(max), max, rolloff: 0.0, fade: Fade::Square, doppler: None }.gain(ear_distance)
}

/// The ambient loops of `sources` heard from `listener` (position, right vector), one per file name, in the order the
/// names first appear. A loop with no object within its maximum distance has gain 0. `ear`: the height of the lowered
/// listener where the game fades by the square ([`Fade::Square`]).
pub fn ambient_mix(sources: &[AmbientSource], params: &AudioParams, listener: ([f32; 3], [f32; 3]), ear: Option<f32>) -> Vec<AmbientMix> {
    let mut groups: Vec<(String, Vec<&AmbientSource>)> = Vec::new();
    for s in sources {
        match groups.iter_mut().find(|(n, _)| n.eq_ignore_ascii_case(s.name)) {
            Some((_, g)) => g.push(s),
            None => groups.push((s.name.to_owned(), vec![s])),
        }
    }
    groups
        .into_iter()
        .map(|(name, group)| {
            let max = group.iter().map(|s| params.maximum_distance_3d * s.factors[1]).fold(0.0, f32::max);
            let offset = |s: &AmbientSource| [s.at[0] - listener.0[0], s.at[1] - listener.0[1], s.at[2] - listener.0[2]];
            let mut power = 0.0;
            let mut nearest: Option<(f32, &AmbientSource)> = None;
            for s in group.iter().copied() {
                let d = offset(s);
                if d[0].abs() > max || d[2].abs() > max {
                    continue;
                }
                let d2 = d[0] * d[0] + d[1] * d[1] + d[2] * d[2];
                let m = params.minimum_distance_3d * s.factors[0];
                let heard2 = ear.map_or(d2, |y| ear_distance2(d, listener.0[1], y));
                power += if m * m <= heard2 { m * m / heard2 } else { 1.0 };
                if nearest.is_none_or(|(n, _)| d2 < n) {
                    nearest = Some((d2, s));
                }
            }
            let (gain, pan) = match nearest {
                Some((d2, s)) if let Some(y) = ear => {
                    let ear2 = ear_distance2(offset(s), listener.0[1], y);
                    (square_gain(d2.sqrt(), ear2.sqrt(), power, max), place(None, listener, s.at).1)
                }
                Some((d2, s)) => {
                    let cap = if d2 > 0.0 { max / d2.sqrt() } else { f32::INFINITY };
                    (power.sqrt().min(cap), place(None, listener, s.at).1)
                }
                None => (0.0, 0.0),
            };
            AmbientMix { name, gain, pan, at: nearest.map(|(_, s)| s.at) }
        })
        .collect()
}

/// The squared distance of an object `offset` from the camera at height `y`, from a listener at height `ear` instead.
fn ear_distance2(offset: [f32; 3], y: f32, ear: f32) -> f32 {
    let dy = offset[1] + y - ear;
    offset[0] * offset[0] + dy * dy + offset[2] * offset[2]
}

struct Loop {
    /// `None`: the file does not resolve; not asked again while the name stays.
    tag: Option<u32>,
    mix: (f32, f32),
}

#[derive(Resource, Default)]
struct AmbientState {
    loops: HashMap<String, Loop>,
    next: u32,
}

pub struct AmbientPlugin;

impl Plugin for AmbientPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<AmbientState>().add_systems(Update, run_ambient.in_set(GameSet::Audio).in_set(crate::app::AudioStep::Ambient));
    }
}

#[allow(clippy::too_many_arguments)]
fn run_ambient(
    link: Option<Res<SimLink>>,
    content: Option<Res<ContentRes>>,
    scene: Option<Res<crate::frontend::scene::MenuScene>>,
    cam: Query<&GlobalTransform, crate::shared::camera::MainCamera>,
    resolver: Option<ResMut<Resolver>>,
    mixer: Option<NonSendMut<Mixer>>,
    local: Option<Res<crate::shared::local_player::LocalPlayer>>,
    camera: super::CameraView,
    places: Query<(&AmbientSound, &GlobalTransform, &InheritedVisibility, &ChildOf)>,
    out_of_sight: Query<(), With<crate::render::fog_objects::OutOfSight>>,
    mut st: ResMut<AmbientState>,
) {
    let (Some(mut resolver), Some(mut mixer)) = (resolver, mixer) else { return };
    let st = &mut *st;
    let listener = cam.iter().next().map(|t| {
        // Sounds are placed in map space; the renderer mirrors Z.
        let (p, r) = (t.translation(), t.right());
        ([p.x, p.y, -p.z], [r.x, r.y, -r.z])
    });
    // No game, or the front end's scenery: no ambient loops.
    let (Some(link), Some(content), None, Some(listener)) = (link, content, scene, listener) else {
        for (_, l) in st.loops.drain() {
            if let Some(tag) = l.tag {
                mixer.backend.stop_tag(tag);
            }
        }
        return;
    };
    let db = &content.0;
    let profile = db.profile();
    // The Armada II family counts only the objects the player sees (read from the executable and the hook, static).
    let sight = profile.is_armada2().then(|| super::sfx::Sight::new(link.curr(), db, local.and_then(|l| l.0), crate::render::units::cinematic_reveal(camera.cine.as_deref())));
    let units = link
        .curr()
        .units
        .iter()
        .filter(|u| sight.as_ref().is_none_or(|s| s.sees(u.id, u.owner)))
        .filter_map(|u| Some((AmbientSound::of(db.unit(u.def)?)?, u.pos.to_f32())));
    // The gate above a map object is hidden until its place was seen and marked while it is out of sight.
    let placed = places
        .iter()
        .filter(|(_, _, shown, gate)| sight.is_none() || shown.get() && !out_of_sight.contains(gate.parent()))
        .map(|(sound, at, _, _)| (sound.clone(), { let p = at.translation(); [p.x, p.y, -p.z] }));
    let sounding: Vec<(AmbientSound, [f32; 3])> = units.chain(placed).collect();
    let sources: Vec<AmbientSource> = sounding.iter().map(|(s, at)| AmbientSource { name: &s.name, at: *at, factors: s.factors }).collect();
    let params = resolver.0.audio_params().unwrap_or_default();
    let ear = (Fade::for_profile(Some(profile)) == Fade::Square).then(|| listener_height(Some(profile), listener.0[1], camera.is_normal()));
    let mixes = ambient_mix(&sources, &params, listener, ear);
    st.loops.retain(|name, l| {
        let keep = mixes.iter().any(|m| m.name.eq_ignore_ascii_case(name));
        if !keep && let Some(tag) = l.tag {
            mixer.backend.stop_tag(tag);
        }
        keep
    });
    for m in mixes {
        let key = m.name.to_ascii_lowercase();
        if !st.loops.contains_key(&key) {
            let tag = resolver.0.resolve(&m.name).map(|sound| {
                let tag = TAG_BASE + st.next;
                st.next = st.next.wrapping_add(1) % 0x1000_0000;
                mixer.backend.play_loop(tag, &sound, Bus::Sfx);
                tag
            });
            st.loops.insert(key.clone(), Loop { tag, mix: (-1.0, 0.0) });
        }
        let Some(l) = st.loops.get_mut(&key) else { continue };
        if let (Some(tag), Some(at)) = (l.tag, m.at) {
            mixer.backend.place_loop(tag, at);
        }
        if let Some(tag) = l.tag
            && ((l.mix.0 - m.gain).abs() > 1e-3 || (l.mix.1 - m.pan).abs() > 1e-3)
        {
            mixer.backend.mix_tag(tag, m.gain, m.pan);
            l.mix = (m.gain, m.pan);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params() -> AudioParams {
        AudioParams { minimum_distance_3d: 50.0, maximum_distance_3d: 3000.0, rolloff_factor: 0.5, ..AudioParams::default() }
    }

    const LISTENER: ([f32; 3], [f32; 3]) = ([0.0; 3], [1.0, 0.0, 0.0]);

    fn source(name: &str, x: f32, factors: [f32; 2]) -> AmbientSource<'_> {
        AmbientSource { name, at: [x, 0.0, 0.0], factors }
    }

    #[test]
    fn objects_naming_one_file_share_one_loop_at_the_nearest_with_their_power_summed() {
        let got = ambient_mix(&[source("hum.wav", 100.0, [1.0, 1.0]), source("HUM.WAV", -100.0, [1.0, 1.0]), source("buzz.wav", 4000.0, [1.0, 1.0])], &params(), LISTENER, None);
        assert_eq!(got.len(), 2);
        // One object at 100 alone would give 50 / 100; two give the square root of twice its power.
        assert_eq!(got[0].name, "hum.wav");
        assert!((got[0].gain - (2.0f32 * 0.25).sqrt()).abs() < 1e-6, "{got:?}");
        // Beyond the maximum distance: silent.
        assert_eq!((got[1].name.as_str(), got[1].gain), ("buzz.wav", 0.0));
        // The nearer object sets the side.
        let left = ambient_mix(&[source("hum.wav", 1000.0, [1.0, 1.0]), source("hum.wav", -150.0, [1.0, 1.0])], &params(), LISTENER, None);
        assert!(left[0].pan < 0.0, "{left:?}");
    }

    #[test]
    fn a_loop_is_shifted_by_the_camera_and_never_by_its_object() {
        use super::super::{Call, NullAudio, Sound, SoundResolver};
        use sta_sim::command::LocalRouter;
        struct Any;
        impl SoundResolver for Any {
            fn resolve(&mut self, name: &str) -> Option<Sound> {
                Some(Sound { name: name.to_owned(), sample_rate: 8000, frames: std::sync::Arc::from(vec![[0.0, 0.0]]) })
            }
        }
        let mut b = sta_content::ContentDb::builder().profile(sta_content::Profile::Fo4);
        for u in sta_content::fake::db().units() {
            let mut u = u.clone();
            u.hardpoints.clear();
            u.sounds.ambient = Some("hum.wav".into());
            b = b.unit(u);
        }
        let db = b.build().unwrap();
        let tl = r#"{ units: [{ id: 1, def: "fx_cruiser", owner: 0, hull: 800, rails: [{ at: 0, pos: { x: 0, y: 0, z: 0 } }, { at: 60, pos: { x: 0, y: 0, z: 120 } }] }], events: [] }"#;
        let source = sta_sim::fake::ScriptedSource::from_json5(tl, &db).unwrap();
        let (null, log) = NullAudio::new();
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(std::time::Duration::from_secs_f64(1.0 / 60.0)))
            .configure_sets(Update, (GameSet::SimLink, GameSet::Audio).chain())
            .insert_non_send(Mixer::new(Box::new(null)))
            .add_plugins((crate::sim_link::SimLinkPlugin, super::super::AudioPlugin::default()))
            .insert_resource(Resolver(Box::new(Any)))
            .insert_resource(ContentRes(std::sync::Arc::new(db)))
            .insert_resource(SimLink::new(Box::new(source), Box::new(LocalRouter::new()), sta_core::PlayerId(0)));
        if !app.is_plugin_added::<AmbientPlugin>() {
            app.add_plugins(AmbientPlugin);
        }
        app.world_mut().spawn((Camera3d::default(), GlobalTransform::from_xyz(0.0, 100.0, 0.0)));
        let mut places = Vec::new();
        for _ in 0..40 {
            app.update();
            for c in log.drain() {
                match c {
                    Call::PlaceLoop { at, .. } => places.push(at),
                    Call::SetSource { .. } => panic!("a loop has no moving source"),
                    _ => {}
                }
            }
        }
        // The loop follows its object's place, with no velocity of its own to hand on.
        assert!(places.len() > 1 && places[places.len() - 1][2] > places[0][2], "{places:?}");
    }

    /// The places of the loops over a map with a humming object at x = 100, whose place the player saw once (`known`) and
    /// sees now (`seen`).
    fn map_object_loops(profile: sta_content::Profile, known: bool, seen: bool) -> Vec<[f32; 3]> {
        use super::super::{Call, NullAudio, Sound, SoundResolver};
        struct Any;
        impl SoundResolver for Any {
            fn resolve(&mut self, name: &str) -> Option<Sound> {
                Some(Sound { name: name.to_owned(), sample_rate: 8000, frames: std::sync::Arc::from(vec![[0.0, 0.0]]) })
            }
        }
        let db = sta_content::ContentDb::builder().profile(profile).build().unwrap();
        let source = sta_sim::fake::ScriptedSource::from_json5("{ units: [], events: [] }", &db).unwrap();
        let (null, log) = NullAudio::new();
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .configure_sets(Update, (GameSet::SimLink, GameSet::Audio).chain())
            .insert_non_send(Mixer::new(Box::new(null)))
            .add_plugins((crate::sim_link::SimLinkPlugin, super::super::AudioPlugin::default()))
            .insert_resource(Resolver(Box::new(Any)))
            .insert_resource(ContentRes(std::sync::Arc::new(db)))
            .insert_resource(SimLink::new(Box::new(source), Box::new(sta_sim::command::LocalRouter::new()), sta_core::PlayerId(0)));
        if !app.is_plugin_added::<AmbientPlugin>() {
            app.add_plugins(AmbientPlugin);
        }
        app.world_mut().spawn((Camera3d::default(), GlobalTransform::from_xyz(0.0, 100.0, 0.0)));
        let gate = app.world_mut().spawn_empty().id();
        if !seen {
            app.world_mut().entity_mut(gate).insert(crate::render::fog_objects::OutOfSight);
        }
        app.world_mut().spawn((
            AmbientSound { name: "hum.wav".into(), factors: [1.0, 1.0] },
            GlobalTransform::from_xyz(100.0, 0.0, -20.0),
            if known { InheritedVisibility::VISIBLE } else { InheritedVisibility::HIDDEN },
            ChildOf(gate),
        ));
        let mut at = Vec::new();
        for _ in 0..3 {
            app.update();
            at.extend(log.drain().into_iter().filter_map(|c| if let Call::PlaceLoop { at, .. } = c { Some(at) } else { None }));
        }
        at
    }

    #[test]
    fn a_map_object_that_is_no_unit_carries_its_loop_where_the_player_sees_it() {
        for profile in sta_content::Profile::ALL {
            assert_eq!(map_object_loops(profile, true, true).last(), Some(&[100.0, 0.0, 20.0]), "{profile:?}");
            for (known, seen) in [(false, false), (true, false)] {
                assert_eq!(map_object_loops(profile, known, seen).is_empty(), profile.is_armada2(), "{profile:?}: known {known}");
            }
        }
    }

    #[test]
    fn each_object_uses_its_own_minimum_factor_and_the_largest_maximum_wins() {
        // Minimum distance 50 x 4 = 200 at 150: full power from that object alone.
        let got = ambient_mix(&[source("hum.wav", 150.0, [4.0, 1.0])], &params(), LISTENER, None);
        assert_eq!(got[0].gain, 1.0);
        // Maximum distance 3000 x 2 reaches an object at 4000 (the other factor 1 does not shrink it), not one at 7000.
        let far = ambient_mix(&[source("hum.wav", 4000.0, [1.0, 2.0]), source("hum.wav", -7000.0, [1.0, 1.0])], &params(), LISTENER, None);
        assert!((far[0].gain - 50.0 / 4000.0).abs() < 1e-6, "{far:?}");
    }

    #[test]
    fn the_reach_is_a_square_on_the_map_plane() {
        // 2500 along both x and z is 3536 away, past the maximum of 3000, but inside the square.
        let corner = AmbientSource { name: "hum.wav", at: [2500.0, 0.0, 2500.0], factors: [1.0, 1.0] };
        let got = ambient_mix(&[corner], &params(), LISTENER, None);
        assert!(got[0].gain > 0.0, "{got:?}");
    }

    #[test]
    fn evolution_and_roots_fade_a_loop_by_the_square_from_the_lowered_listener() {
        // Level with the object the lowered listener is the camera: one object at 1000 of minimum 50 and maximum 3000
        // plays from a minimum distance of 50.
        let gain = |got: &[AmbientMix]| got[0].gain;
        let one = ambient_mix(&[source("hum.wav", 1000.0, [1.0, 1.0])], &params(), LISTENER, Some(0.0));
        assert!((gain(&one) - (2000.0f32 / 2950.0).powi(2)).abs() < 1e-5, "{one:?}");
        // Four at one place: twice the minimum distance.
        let four = ambient_mix(&std::array::from_fn::<_, 4, _>(|_| source("hum.wav", 1000.0, [1.0, 1.0])), &params(), LISTENER, Some(0.0));
        assert!((gain(&four) - (2000.0f32 / 2900.0).powi(2)).abs() < 1e-5, "{four:?}");
        // The camera 2000 above the object, the listener 600: as near as the listener is, not the camera.
        let above = ([0.0, 2000.0, 0.0], [1.0, 0.0, 0.0]);
        let high = ambient_mix(&[source("hum.wav", 0.0, [1.0, 1.0])], &params(), above, Some(600.0));
        let min = 2000.0 * 50.0 / 600.0;
        assert!((gain(&high) - (2400.0f32 / (3000.0 - min)).powi(2)).abs() < 1e-5, "{high:?}");
        // Silent at the maximum distance; a stock loop is not.
        let far = [source("hum.wav", 3000.0, [1.0, 1.0])];
        assert_eq!(gain(&ambient_mix(&far, &params(), LISTENER, Some(0.0))), 0.0);
        assert!(gain(&ambient_mix(&far, &params(), LISTENER, None)) > 0.0);
    }
}
