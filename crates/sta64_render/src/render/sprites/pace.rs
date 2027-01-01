//! How fast the sprite tables' animations play in each game: the clock they read ([`sprite_time`]) and what a weapon's
//! `spriteDuration` does to their length ([`weapon_length`]).
//!
//! Where the length is the animation's own, the tables the match draws from are a copy with the lengths its weapons set
//! ([`paced`]), put in place by [`follow_weapons`]: lights, shots and particles all look their animation up there, so
//! none of them needs the rule. Menus and the model viewer keep the tables as written, and explosions read those too
//! ([`WrittenSprites`]).

use std::collections::BTreeMap;
use std::sync::Arc;

use bevy::prelude::*;
use sta_assets::a2fmt::spr::SpriteTable;
use sta_content::match_classes::MatchClasses;
use sta_content::{ContentDb, Profile, WeaponDef};
use sta_sim::TICK_HZ;

use super::SpriteTables;
use crate::clock::AnimClock;
use crate::sim_link::{ContentRes, SimLink};

/// Which clock the sprites' animations read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SpriteTime {
    /// The game's clock, which stands in a player's and in a mission script's pause and follows the game speed; real
    /// time while a script has the world paused and a movie plays in the cinematic window.
    Game,
    /// Real time, through a pause.
    Real,
}

pub(super) fn sprite_time(profile: Profile) -> SpriteTime {
    match profile {
        // Read from the executables, static.
        Profile::Sta1Classic | Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => SpriteTime::Game,
        Profile::Native => SpriteTime::Real, // Ours.
    }
}

/// A mission script's pause of the world: the steps go on in it, the game's clock does not.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct ScriptPause {
    /// Whether the last step was held.
    pub now: bool,
    /// The steps held so far in the match.
    pub held: u64,
}

impl SpriteTime {
    /// The time of a frame in seconds; `movie`: one plays in the cinematic window.
    pub(super) fn seconds(self, clock: &AnimClock, script: ScriptPause, movie: bool) -> f64 {
        match self {
            SpriteTime::Real => clock.wall(),
            SpriteTime::Game if script.now && movie => clock.wall(),
            SpriteTime::Game => {
                // Between two held steps the clock does not move either.
                let part = if script.now { clock.alpha() as f64 } else { 0.0 };
                clock.game_time() - (script.held as f64 + part) / TICK_HZ as f64
            }
        }
    }
}

/// What the `spriteDuration` of a weapon's ordnance sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum WeaponLength {
    /// The length of the last `@anim` on its sprite's line, for everything that names that animation: the engines add
    /// each animation at the head of the sprite's list and set the one at the head. A missing key sets
    /// [`ENGINE_LENGTH`].
    Animation {
        /// A length of zero or below is set too; else it leaves the animation alone.
        zero_too: bool,
    },
    /// The pace of its own sprite's shots, only with the key and above zero.
    OwnShots,
}

pub(super) fn weapon_length(profile: Profile) -> WeaponLength {
    match profile {
        // Read from the executable, static.
        Profile::Sta1Classic => WeaponLength::Animation { zero_too: true },
        // Read from the executable, static; the Fleet Operations engines run the same code, and their hooks' weapon
        // classes are built on it (read from the hooks, static).
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => WeaponLength::Animation { zero_too: false },
        Profile::Native => WeaponLength::OwnShots, // Ours.
    }
}

/// The `spriteDuration` in seconds of an ordnance whose files never set it, in all five original games (read from the
/// executables, static).
const ENGINE_LENGTH: f32 = 4.0;

/// `written` with the lengths the weapons of the match give its animations; `None` where they change nothing. The
/// originals set a length when they load the weapon's class, so one the match cannot bring into play sets none.
///
/// Of several weapons that set one animation the last in the order of the content counts (the originals: the one
/// loaded last; docs/DIFFERENCES.md).
pub(super) fn paced(written: &SpriteTable, content: &ContentDb, classes: &MatchClasses) -> Option<SpriteTable> {
    let WeaponLength::Animation { zero_too } = weapon_length(content.profile()) else { return None };
    let mut lengths = BTreeMap::new();
    for look in classes.weapons().filter_map(|key| content.weapon(key)).map(|w| &w.look) {
        let length = look.sprite_duration.unwrap_or(ENGINE_LENGTH);
        if length <= 0.0 && !zero_too {
            continue;
        }
        let Some(sprite) = look.sprite.as_deref().and_then(|name| written.sprite(name)) else { continue };
        // The animation a name stands for is the last one defined under it, as `SpriteTable::animation` has it.
        let set = sprite.anims.iter().rev().find_map(|id| written.animations.iter().rposition(|a| a.id.eq_ignore_ascii_case(id)));
        if let Some(i) = set {
            lengths.insert(i, length);
        }
    }
    lengths.retain(|&i, length| written.animations[i].length != *length);
    if lengths.is_empty() {
        return None;
    }
    let mut table = written.clone();
    for (i, length) in lengths {
        table.animations[i].length = length;
    }
    Some(table)
}

/// The length a shot of `sprite` plays its first animation over where that is the sprite's own matter
/// ([`WeaponLength::OwnShots`]): the last weapon in the order of the content that names the sprite and sets one.
pub(in crate::render) fn own_shot_length(content: &ContentDb, sprite: &str) -> Option<f32> {
    match weapon_length(content.profile()) {
        WeaponLength::Animation { .. } => None,
        WeaponLength::OwnShots => last_length(content.weapons(), sprite),
    }
}

fn last_length<'a>(weapons: impl Iterator<Item = &'a WeaponDef>, sprite: &str) -> Option<f32> {
    weapons
        .filter(|w| w.look.sprite.as_deref().is_some_and(|s| s.eq_ignore_ascii_case(sprite)))
        .filter_map(|w| w.look.sprite_duration.filter(|d| *d > 0.0))
        .last()
}

/// The sprite tables as written, while a match draws from a copy with other lengths.
#[derive(Resource)]
pub(super) struct WrittenTables(Arc<SpriteTable>);

/// The sprite tables as written, in a match too: what an explosion plays at. Its flipbook ends it, and in the originals
/// its pace depends on which of the match's weapons was loaded last (docs/DIFFERENCES.md).
#[derive(bevy::ecs::system::SystemParam)]
pub(in crate::render) struct WrittenSprites<'w> {
    shown: Res<'w, SpriteTables>,
    written: Option<Res<'w, WrittenTables>>,
}

impl WrittenSprites<'_> {
    pub(in crate::render) fn table(&self) -> &SpriteTable {
        self.written.as_ref().map_or(&self.shown.0, |w| &w.0)
    }
}

/// The tables in use in a match, and what they were made from.
pub(super) struct Paced {
    written: Arc<SpriteTable>,
    content: Arc<ContentDb>,
    /// [`SimLink::game`].
    game: u64,
    /// The tick and the number of units at the last look for new classes; an editor places units between ticks.
    looked: Option<(sta_sim::Tick, usize)>,
    classes: MatchClasses,
    shown: Arc<SpriteTable>,
}

/// Gives the match tables with its weapons' lengths, and the written ones back when it ends. Tables loaded from a new
/// mount are taken as the written ones.
///
/// The match's weapons are those its units and the classes its seats' races preload lead to ([`MatchClasses`]), seen by
/// the player or not. A unit of a class that none of the others led to (a mission's reinforcement) adds its own when it
/// comes in.
pub(super) fn follow_weapons(
    mut commands: Commands,
    tables: Option<ResMut<SpriteTables>>,
    (content, link): (Option<Res<ContentRes>>, Option<Res<SimLink>>),
    state: Option<Res<State<crate::app::AppState>>>,
    flow: Option<Res<crate::shared::run::Flow>>,
    mut paced_now: Local<Option<Paced>>,
) {
    let Some(mut tables) = tables else { return };
    let running = crate::shared::run::match_running(state, flow);
    let of_match = content.zip(link).filter(|_| running);
    // Another match, or tables that are not this system's: start again from the written ones.
    let keep = |p: &Paced| {
        Arc::ptr_eq(&p.shown, &tables.0) && of_match.as_ref().is_some_and(|(c, l)| Arc::ptr_eq(&c.0, &p.content) && l.game() == p.game)
    };
    if let Some(p) = paced_now.take_if(|p| !keep(p)) {
        commands.remove_resource::<WrittenTables>();
        // Written only where it differs: a write makes every sprite node look its animation up again.
        if Arc::ptr_eq(&p.shown, &tables.0) && !Arc::ptr_eq(&p.written, &tables.0) {
            tables.0 = p.written;
        }
    }
    let Some((content, link)) = of_match else { return };
    let p = paced_now.get_or_insert_with(|| {
        commands.insert_resource(WrittenTables(tables.0.clone()));
        Paced { written: tables.0.clone(), content: content.0.clone(), game: link.game(), looked: None, classes: default(), shown: tables.0.clone() }
    });
    let units = &link.curr().units;
    let now = Some((link.curr().tick, units.len()));
    if p.looked == now {
        return;
    }
    let mut more = false;
    if p.looked.is_none() {
        let preloaded = link.seat_races().iter().flat_map(|race| p.content.race_preload_units(race));
        for unit in preloaded.filter_map(|odf| p.content.key(odf)) {
            more |= p.classes.add(&p.content, unit);
        }
    }
    p.looked = now;
    for unit in units {
        more |= p.classes.add(&p.content, unit.def);
    }
    if !more {
        return;
    }
    let table = paced(&p.written, &p.content, &p.classes);
    if table.as_ref().unwrap_or(&p.written).animations != p.shown.animations {
        p.shown = table.map_or_else(|| p.written.clone(), Arc::new);
        tables.0 = p.shown.clone();
    }
}

#[cfg(test)]
mod tests;
