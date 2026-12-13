//! Unit voices: what a unit says when selected or ordered, and under-attack alerts (AUD-03).
//!
//! The rules are each original engine's (read from the executable, static), per profile:
//!
//! - **Topic per order** ([`topic_for_order`]): a move-type order says `eventMove`, stop
//!   `eventStop`, an attack `eventAttack` (nothing else when it is absent), repair `eventRepair`
//!   (with no own shipyard a fixed advisor line instead), transport `eventTransport` (ships only),
//!   the alerts `eventRedAlert`/`eventYellowAlert`/`eventGreenAlert` (absent: a fixed advisor
//!   line, except under Fleet Operations 3.x), build, mine, search and destroy, autonomy and
//!   colonize `eventAcknowledge`; decommission and recrew a fixed advisor line, never an ODF key.
//! - **Slots** ([`slot`]): a key the profile's engine does not read is absent; a name the
//!   events table does not have (exact case) stands for its first, empty event: silence.
//! - **Fleet Operations combat variants** ([`fo_variant`], Fo3, FleetOps4, Fo4).
//! - **Speaker**: only the local player's units; the first ordered (or selected) unit speaks
//!   and, when it has no line, nobody does: no fall-through to the next unit.
//! - **Armada I** suppresses the same captain topic said again within a second, globally.
//! - Timing is the events table's: `TriggerInterval`, `Voice` and `SoundPriority` act in
//!   [`super::EventGate`] for every line on [`Bus::Voice`], not here.
//!
//! - A [`SimEvent::CloakStarted`] on one of the local player's craft says its `eventCloakEngage` or
//!   `eventCloakDisengage` (#1739).
//! - A [`SimEvent::NebulaEntered`] or [`SimEvent::NebulaWarning`] on one of the local player's
//!   craft plays the computer's nebula line ([`ENTERING_DANGEROUS_NEBULA`],
//!   [`NEBULA_DEATH_IMMINENT`]), Armada II family only (#1740). The simulation says the warning on
//!   every tick its rule holds; [`super::EventGate`]'s `TriggerInterval` spaces it. The original's
//!   voice call plays an event that is not `Global` only when the craft's team is the local
//!   player's (read from the executable, static), and neither stock event is `Global`; a craft
//!   the warning's hit destroyed still counts as the player's.
//! - A [`SimEvent::Hit`] on one of the local player's units by another player plays
//!   [`VoiceNames::base_under_attack`] for a facility and [`VoiceNames::fleet_engaged`]
//!   for a ship (both stock advisor events), as often as their `TriggerInterval` allows.
//!
//! While a script's cineractive is on ([`crate::ui::presentation::CineractiveState`]) all of
//! these are dropped, not queued; scripted voice lines are unaffected.
//!
//! Race: [`sync_race`] passes on the race the local player chose ([`crate::game::LocalRace`]),
//! else the race most of its units belong to ([`sta_content::dominant_race`]), when it changes.
//! It applies to every event-named sound, so advisor lines of AUD-02 and AUD-04 follow it too.

use std::collections::HashMap;

use bevy::prelude::*;
use bevy::time::Real;
use sta_content::{Profile, UnitDef, VoiceTopic};
use sta_sim::command::AlertState;
use sta_sim::event::SimEvent;
use sta_sim::{EntityId, PlayerId};

use super::{Resolver, play_sounds};
use crate::app::GameSet;
use crate::render::units::LocalPlayer;
use crate::sim_link::{Bus, ContentRes, OrderIssued, OrderKind, PlaySound, Selection, SelectionChanged, SimLink, SimMsg, StopSounds};

/// Event names for alerts, which no ODF carries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoiceNames {
    pub base_under_attack: String,
    pub fleet_engaged: String,
}

impl Default for VoiceNames {
    fn default() -> Self {
        Self { base_under_attack: "BaseUnderAttack".into(), fleet_engaged: "EnemyEngaged".into() }
    }
}

/// Settings of the voice layer.
#[derive(Resource, Debug, Clone, PartialEq, Default)]
pub struct VoiceConfig {
    pub names: VoiceNames,
}

// Fixed advisor event names the engines say where no ODF key applies (lookup names into the
// install's events table; read from the executable, static).
const COMPUTER_RED_ALERT: &str = "ComputerRedAlert";
const COMPUTER_YELLOW_ALERT: &str = "ComputerYellowAlert";
const COMPUTER_GREEN_ALERT: &str = "ComputerGreenAlert";
const CANNOT_REPAIR: &str = "CannotRepair";
const SHIP_DECOMMISSION: &str = "ShipDecommission";
const STATION_DECOMMISSION: &str = "StationDecommission";
const STATION_RECREWING: &str = "StationRecrewing";
// The computer's nebula lines (a lookup name into the install's events table; read from the
// executable, static): said on entering a dangerous nebula, and on low crew or shields in one.
const ENTERING_DANGEROUS_NEBULA: &str = "EnteringDangerousNebula";
const NEBULA_DEATH_IMMINENT: &str = "NebulaDeathImminent";

/// What a unit says: one of its voice topics, or a fixed advisor line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Line {
    Topic(VoiceTopic),
    Computer(&'static str),
}

/// What the order handler needs to know about the speaker.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Speaker {
    /// A station (the class's station flag): no transport line, the station decommission line.
    pub station: bool,
    /// The speaker's team has a shipyard (repair line, else the cannot-repair line).
    pub has_shipyard: bool,
}

fn is_fleet_ops(profile: Profile) -> bool {
    matches!(profile, Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4)
}

/// The line an order says, by the original engine's order handler (read from the executable,
/// static). `None`: silent.
pub fn topic_for_order(profile: Profile, kind: OrderKind, who: Speaker) -> Option<Line> {
    let repair = || Some(if who.has_shipyard { Line::Topic(VoiceTopic::Repair) } else { Line::Computer(CANNOT_REPAIR) });
    Some(match kind {
        // Forming up is one of the move-type commands.
        OrderKind::Move | OrderKind::Formation => Line::Topic(VoiceTopic::Move),
        OrderKind::Stop => Line::Topic(VoiceTopic::Stop),
        OrderKind::Attack => Line::Topic(VoiceTopic::Attack),
        // INTERIM: a special-weapon order says eventAcknowledge; the weapon's `speakOnAttack`
        // (silent) and `attackSpeech` (eventAttack) are not read yet.
        OrderKind::Build | OrderKind::Mine | OrderKind::Acknowledge | OrderKind::Special => Line::Topic(VoiceTopic::Acknowledge),
        OrderKind::Transport if who.station => return None,
        OrderKind::Transport => Line::Topic(VoiceTopic::Transport),
        OrderKind::Repair | OrderKind::RepairAt(_) => return repair(),
        // Roots disables the super-repair branch, so the order takes the plain repair path.
        OrderKind::PriorityRepair if profile == Profile::Fo4 => return repair(),
        OrderKind::PriorityRepair => Line::Topic(VoiceTopic::Acknowledge),
        OrderKind::Alert(AlertState::Red) => Line::Topic(VoiceTopic::RedAlert),
        OrderKind::Alert(AlertState::Yellow) => Line::Topic(VoiceTopic::YellowAlert),
        OrderKind::Alert(AlertState::Green) => Line::Topic(VoiceTopic::GreenAlert),
        OrderKind::Decommission => Line::Computer(if who.station { STATION_DECOMMISSION } else { SHIP_DECOMMISSION }),
        OrderKind::Recrew => Line::Computer(STATION_RECREWING),
        // The engines say eventCloakEngage/Disengage when the cloak's state changes, not on the
        // order (see `SimEvent::CloakStarted` in `run_voices`).
        _ => return None,
    })
}

/// A voice slot as the engine reads it from the ODF.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Slot {
    /// The key is absent: the unit says nothing, and an alert falls back to its advisor line.
    Absent,
    /// The key names an event the table does not have (or, Fleet Operations 3.x, is absent):
    /// the table's first, empty event: silence, and no alert fallback.
    Silent,
    Event(String),
}

/// The slot of `topic` for `def` under `profile`. `known` says whether the events table has an
/// event of exactly that name.
pub fn slot(profile: Profile, def: &UnitDef, topic: VoiceTopic, known: &dyn Fn(&str) -> bool) -> Slot {
    let name = if topic.read_in(profile) { def.sounds.voice.get(topic) } else { None };
    match (topic.base(), name) {
        (_, Some(n)) if known(n) => Slot::Event(n.to_owned()),
        // A combat variant naming an unknown event says its stock topic's event.
        (Some(base), Some(_)) => slot(profile, def, base, known),
        (None, Some(_)) => Slot::Silent,
        // The 3.x hook reads an absent stock key as the empty first event, an absent variant as
        // its stock topic; the 4.x hooks and the plain engines leave both absent.
        (None, None) if profile == Profile::Fo3 => Slot::Silent,
        (Some(base), None) if profile == Profile::Fo3 => slot(profile, def, base, known),
        (_, None) => Slot::Absent,
    }
}

/// The combat situation around a unit, for the Fleet Operations variants.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Combat {
    pub enemies: u32,
    pub enemy_power: f32,
    pub friendly_power: f32,
    /// Seconds since the unit was last in combat.
    pub since_combat: Option<f64>,
}

/// The Fleet Operations hooks' choice of a combat variant (read from the executable, static;
/// the same in the 3.x and 4.x hooks): selecting with enemies around says the easy, normal or
/// hard combat line by the ratio of enemy power to friendly power plus the unit's
/// `attackPower` (below 0.6, above 1.5); without enemies within 60 s of combat, the after-combat
/// line; repairing with enemies around, the combat repair line; a move of more than 500 units
/// with enemies around, the flee line.
pub fn fo_variant(topic: VoiceTopic, c: &Combat, attack_power: f32, move_dist_sq: Option<f32>) -> VoiceTopic {
    match topic {
        VoiceTopic::Select if c.enemies > 0 => {
            let ratio = c.enemy_power / (c.friendly_power + attack_power);
            if ratio > 1.5 {
                VoiceTopic::SelectHardCombat
            } else if ratio < 0.6 {
                VoiceTopic::SelectEasyCombat
            } else {
                VoiceTopic::SelectCombat
            }
        }
        VoiceTopic::Select if c.since_combat.is_some_and(|s| s < 60.0) => VoiceTopic::SelectAfterCombat,
        VoiceTopic::Repair if c.enemies > 0 => VoiceTopic::RepairCombat,
        VoiceTopic::Move if c.enemies > 0 && move_dist_sq.is_some_and(|d| d > 250_000.0) => VoiceTopic::MoveFleeCombat,
        t => t,
    }
}

/// The event name a unit says for `line`, or `None` (silent).
pub fn say(profile: Profile, def: &UnitDef, line: Line, combat: &Combat, move_dist_sq: Option<f32>, known: &dyn Fn(&str) -> bool) -> Option<String> {
    let topic = match line {
        Line::Computer(name) => return Some(name.to_owned()),
        Line::Topic(t) if is_fleet_ops(profile) => fo_variant(t, combat, def.attack_power.map_or(0.0, |p| p.to_f32()), move_dist_sq),
        Line::Topic(t) => t,
    };
    match slot(profile, def, topic, known) {
        Slot::Event(name) => Some(name),
        Slot::Silent => None,
        Slot::Absent => match topic {
            VoiceTopic::RedAlert => Some(COMPUTER_RED_ALERT.to_owned()),
            VoiceTopic::YellowAlert => Some(COMPUTER_YELLOW_ALERT.to_owned()),
            VoiceTopic::GreenAlert => Some(COMPUTER_GREEN_ALERT.to_owned()),
            _ => None,
        },
    }
}

/// Armada I's suppression of a captain topic said again within a second (read from the
/// executable, static; Armada II writes the same fields and never reads them).
#[derive(Debug, Default)]
pub struct SameTopic {
    last: Option<(VoiceTopic, f64)>,
}

impl SameTopic {
    pub const WINDOW: f64 = 0.999;

    /// Whether `topic` may be said at `now`; records it if so.
    pub fn admit(&mut self, now: f64, topic: VoiceTopic) -> bool {
        if self.last.is_some_and(|(t, at)| t == topic && now - at <= Self::WINDOW) {
            return false;
        }
        self.last = Some((topic, now));
        true
    }
}

#[derive(Resource, Default)]
struct VoiceState {
    same_topic: SameTopic,
    /// When each own unit last took part in a fight (hit or was hit), for the after-combat line.
    last_combat: HashMap<EntityId, f64>,
}

/// Adds the select / order / alert voices and the race hook.
pub struct VoicePlugin;

impl Plugin for VoicePlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<SimMsg>()
            .add_message::<OrderIssued>()
            .add_message::<SelectionChanged>()
            .add_message::<PlaySound>()
            .add_message::<StopSounds>()
            .init_resource::<VoiceConfig>()
            .init_resource::<VoiceState>()
            .init_resource::<Selection>()
            .add_systems(Update, (sync_race, run_voices).chain().in_set(GameSet::Audio).before(play_sounds));
    }
}

/// Tell the resolver the local player's race, when it changes.
fn sync_race(
    link: Option<Res<SimLink>>,
    content: Option<Res<ContentRes>>,
    local: Option<Res<LocalPlayer>>,
    chosen: Option<Res<crate::game::LocalRace>>,
    mut resolver: ResMut<Resolver>,
    mut sent: Local<Option<Option<String>>>,
) {
    let (Some(link), Some(content), Some(me)) = (link, content, local.and_then(|l| l.0)) else { return };
    // The race the player chose (what the HUD and the music follow; `events.dat` tags its sounds
    // by the owning player's race, so a captured ship speaks the captor's). Without a chosen
    // race (the viewer, a bench scene), the race most of the player's units belong to, never
    // the first unit's: a skirmish start begins with shared helper units (`all_ai_pod`, race
    // `borg`) that are nobody's race.
    let race = chosen.map(|c| c.name.clone()).filter(|n| !n.trim().is_empty()).or_else(|| {
        sta_content::dominant_race(link.curr().units.iter().filter(|u| u.owner == me).filter_map(|u| content.0.unit(u.def)).map(|d| d.race.as_str())).map(str::to_owned)
    });
    if race.is_some() && sent.as_ref() != Some(&race) {
        resolver.0.set_race(race.as_deref());
        *sent = Some(race);
    }
}

/// A station by its ODF class (`EntityKind`), not by a top speed of zero: a station can inherit a speed.
fn is_facility(def: &UnitDef) -> bool {
    sta_sim::world::EntityKind::of_def(def) == sta_sim::world::EntityKind::Station
}

#[allow(clippy::too_many_arguments)]
fn run_voices(
    time: Option<Res<Time<Real>>>,
    link: Option<Res<SimLink>>,
    scene: Option<Res<crate::frontend::scene::MenuScene>>,
    content: Option<Res<ContentRes>>,
    local: Option<Res<LocalPlayer>>,
    cfg: Res<VoiceConfig>,
    (selection, resolver): (Res<Selection>, Res<Resolver>),
    mut selected: MessageReader<SelectionChanged>,
    mut orders: MessageReader<OrderIssued>,
    mut sim: MessageReader<SimMsg>,
    cine: Option<Res<crate::ui::presentation::CineractiveState>>,
    (script_sounds, movies): (Option<Res<crate::ui::presentation::ScriptSounds>>, Option<Res<crate::media::Movies>>),
    mut was_cutscene: Local<bool>,
    mut st: ResMut<VoiceState>,
    mut out: MessageWriter<PlaySound>,
    mut stop: MessageWriter<StopSounds>,
) {
    let cutscene = crate::ui::presentation::cutscene_running(cine);
    // A line of ours still playing when the cutscene starts is cut. Only `Bus::Voice`'s static
    // sounds stop (alerts and acknowledgements): scripted lines are on `Bus::Ui` and a movie's
    // sound is a stream the mixer does not list, so neither is touched.
    if cutscene && !*was_cutscene {
        stop.write(StopSounds { bus: Bus::Voice });
    }
    *was_cutscene = cutscene;
    // Also dropped (not queued) while a script's message or music plays or a movie plays.
    let silenced = crate::ui::presentation::event_voices_silenced(cutscene, script_sounds.as_deref(), movies.as_deref());
    // The menu scene's ships are scenery: no unit speaks in the front end. Nor during a script's
    // cineractive: its alerts and acknowledgements clash with the narration, and what happens
    // meanwhile is dropped, not queued for afterwards (the script's own lines go through
    // `ui::presentation`, not here). The Armada II event audio queue drops (does not queue) a
    // request in those states, and while a script stream plays or a movie plays (read from the
    // executable, static; not measured on the running original).
    let (Some(link), Some(content), None, false) = (link, content, scene, silenced) else {
        selected.clear();
        orders.clear();
        sim.clear();
        return;
    };
    let st = &mut *st;
    let db = &content.0;
    let profile = db.profile();
    let now = time.map_or(0.0, |t| t.elapsed_secs_f64());
    let me: PlayerId = local.and_then(|l| l.0).unwrap_or(link.player());
    let view = link.curr();
    let def_of = |id: EntityId| view.unit(id).or_else(|| link.prev().unit(id)).and_then(|u| db.unit(u.def));
    let mine = |id: EntityId| view.unit(id).is_some_and(|u| u.owner == me);
    let known = |n: &str| resolver.0.event(n).is_some();
    let has_shipyard = || view.units.iter().any(|u| u.owner == me && db.unit(u.def).is_some_and(|d| d.class.0 == "shipyard"));
    // Fights first, so a select in the same frame already knows the unit was in combat.
    let mut hits = Vec::new();
    let mut cloaks = Vec::new();
    let mut nebula = Vec::new();
    for SimMsg(ev) in sim.read() {
        match ev {
            SimEvent::NebulaEntered { id } => nebula.push((*id, ENTERING_DANGEROUS_NEBULA)),
            SimEvent::NebulaWarning { id } => nebula.push((*id, NEBULA_DEATH_IMMINENT)),
            SimEvent::Hit { target, by, .. } => hits.push((*target, *by)),
            SimEvent::CloakStarted { id, on, .. } => cloaks.push((*id, *on)),
            _ => {}
        }
    }
    for &(target, by) in &hits {
        for id in [target, by] {
            if mine(id) {
                st.last_combat.insert(id, now);
            }
        }
    }
    // INTERIM: the enemy count and powers of the unit's combat situation are not tracked yet, so
    // only the after-combat variant can apply.
    let mut speak = |st: &mut VoiceState, id: EntityId, line: Line, move_dist_sq: Option<f32>| {
        let Some(def) = def_of(id) else { return };
        let combat = Combat { since_combat: st.last_combat.get(&id).map(|t| now - t), ..Combat::default() };
        let Some(name) = say(profile, def, line, &combat, move_dist_sq, &known) else { return };
        if let Line::Topic(t) = line
            && profile == Profile::Sta1Classic
            && !st.same_topic.admit(now, t)
        {
            return;
        }
        out.write(PlaySound { name, at: None, bus: Bus::Voice });
    };

    if selected.read().count() > 0 {
        // Only the player's own units speak when selected, not an enemy structure being looked at.
        if let Some(id) = selection.0.iter().copied().find(|&id| mine(id)) {
            speak(st, id, Line::Topic(VoiceTopic::Select), None);
        }
    }
    for o in orders.read() {
        // The first of the ordered units speaks; if it has nothing to say, nobody does.
        let Some(&id) = o.units.iter().find(|&&id| mine(id)) else { continue };
        let who = Speaker { station: def_of(id).is_some_and(is_facility), has_shipyard: has_shipyard() };
        // A tender assisting a friendly ship is giving service. A yard is
        // irrelevant to that acknowledgement. The sim still judges beam eligibility.
        let assisting = matches!(o.kind, OrderKind::RepairAt(target)
        if profile.is_armada2()
            && target != id
            && def_of(id).is_some_and(|d| d.class.0 == "repairship")
            && view.unit(target).is_some_and(|u| {
                sta_sim::context::is_friend(view, me, u.owner)
                    && u.hull[0] > sta_sim::Fixed::ZERO
                    && !u.flags.contains(sta_sim::view::UnitFlags::DYING)
                    && db.unit(u.def).is_some_and(|d| {
                        sta_sim::world::EntityKind::of_def(d) == sta_sim::world::EntityKind::Craft
                    })
            }));
        let line = if assisting {
            Line::Topic(VoiceTopic::RepairTargetShip)
        } else if let Some(line) = topic_for_order(profile, o.kind, who) {
            line
        } else {
            continue;
        };
        let dist_sq = o.to.zip(view.unit(id).map(|u| u.pos)).map(|(to, at)| {
            let (a, b) = (to.to_f32(), at.to_f32());
            (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)
        });
        speak(st, id, line, dist_sq);
    }
    // A cloak's state change: the craft says `eventCloakEngage` when an engage is accepted and
    // `eventCloakDisengage` when a disengage starts (read from the executable, static; gated on
    // the craft flag, and stations are craft objects, so a station with the key speaks too). Said for
    // the local player's own units, once per change.
    for (id, on) in cloaks {
        if mine(id) {
            speak(st, id, Line::Topic(if on { VoiceTopic::CloakEngage } else { VoiceTopic::CloakDisengage }), None);
        }
    }
    // A craft the nebula's hit destroyed this tick is only in the previous view.
    let owned = |id: EntityId| view.unit(id).or_else(|| link.prev().unit(id)).is_some_and(|u| u.owner == me);
    for (id, name) in nebula {
        if owned(id) {
            speak(st, id, Line::Computer(name), None);
        }
    }
    for (target, by) in hits {
        let owner_of = |id: &EntityId| view.unit(*id).or_else(|| link.prev().unit(*id)).map(|u| u.owner);
        if owner_of(&target) != Some(me) || owner_of(&by).is_none_or(|o| o == me) {
            continue;
        }
        let facility = def_of(target).is_some_and(is_facility);
        let name = if facility { &cfg.names.base_under_attack } else { &cfg.names.fleet_engaged };
        out.write(PlaySound { name: name.clone(), at: None, bus: Bus::Voice });
    }
}

#[cfg(test)]
mod tests {
    use super::super::{AudioPlugin, Call, CallLog, EventInfo, Mixer, NullAudio, Sound, SoundResolver};
    use super::*;
    use bevy::time::TimeUpdateStrategy;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;
    use sta_content::ContentDb;
    use sta_sim::command::LocalRouter;
    use sta_sim::fake::ScriptedSource;

    /// Resolves every name; records the race it was given. Every name is an event except those
    /// starting with `Unknown`; the alerts have a 20 s interval, the rest none.
    struct Any(Arc<Mutex<Vec<Option<String>>>>);
    impl SoundResolver for Any {
        fn resolve(&mut self, name: &str) -> Option<Sound> {
            Some(Sound { name: name.to_owned(), sample_rate: 8000, frames: Arc::from(vec![[0.0, 0.0]]) })
        }
        fn set_race(&mut self, race: Option<&str>) {
            self.0.lock().unwrap().push(race.map(str::to_owned));
        }
        fn event(&self, name: &str) -> Option<EventInfo> {
            let id = name.bytes().fold(7usize, |h, b| h.wrapping_mul(31).wrapping_add(b as usize));
            let interval = if matches!(name, "BaseUnderAttack" | "EnemyEngaged") { 20.0 } else { 0.0 };
            (!name.starts_with("Unknown")).then_some(EventInfo { id, voice: true, priority: 1, interval, global: false })
        }
    }

    fn known(n: &str) -> bool {
        !n.starts_with("Unknown")
    }

    fn voiced(name: &str, keys: &[(VoiceTopic, &str)]) -> UnitDef {
        let mut d = UnitDef::new(name, "craft");
        for (t, n) in keys {
            d.sounds.voice.set(*t, Some((*n).into()));
        }
        d
    }

    fn db(profile: Profile) -> ContentDb {
        let mut cruiser = voiced("cruiser", &[(VoiceTopic::Select, "CruiserSelect"), (VoiceTopic::Move, "CruiserMove"), (VoiceTopic::Acknowledge, "CruiserAck"), (VoiceTopic::CloakEngage, "CruiserCloak"), (VoiceTopic::CloakDisengage, "CruiserUncloak")]);
        cruiser.race = "federation".into();
        cruiser.movement = sta_content::MoveStats::from_f32(100.0, 1.0, 1.0, 1.0, 0.2);
        let mut warbird = voiced("warbird", &[(VoiceTopic::Select, "WarbirdSelect"), (VoiceTopic::Move, "WarbirdMove"), (VoiceTopic::Attack, "WarbirdAttack")]);
        warbird.race = "romulan".into();
        warbird.movement = cruiser.movement;
        let mut mute = UnitDef::new("mute", "craft");
        mute.movement = cruiser.movement;
        let mut base = UnitDef::new("base", "starbase");
        base.race = "federation".into();
        base.sounds.voice.set(VoiceTopic::CloakEngage, Some("BaseCloak".into()));
        // A shared helper unit of another race, as Roots' start loadouts open with.
        let mut pod = UnitDef::new("pod", "starbase");
        pod.race = "borg".into();
        let mut tender = UnitDef::new("tender", "repairship");
        tender
            .sounds
            .voice
            .set(VoiceTopic::RepairTargetShip, Some("HelpShip".into()));
        tender.movement = cruiser.movement;
        ContentDb::builder()
            .profile(profile)
            .unit(tender)
            .unit(cruiser)
            .unit(warbird)
            .unit(mute)
            .unit(base)
            .unit(pod)
            .build()
            .unwrap()
    }

    const WORLD: &str = r#"{ units: [
        { id: 1, def: "cruiser", owner: 0, rails: [{ at: 0, pos: { x: 0, y: 0, z: 0 } }] },
        { id: 2, def: "warbird", owner: 0, rails: [{ at: 0, pos: { x: 10, y: 0, z: 0 } }] },
        { id: 3, def: "mute", owner: 0, rails: [{ at: 0, pos: { x: 20, y: 0, z: 0 } }] },
        { id: 4, def: "base", owner: 0, rails: [{ at: 0, pos: { x: 30, y: 0, z: 0 } }] },
        { id: 9, def: "warbird", owner: 1, rails: [{ at: 0, pos: { x: 500, y: 0, z: 0 } }] },
      ], events: [] }"#;

    struct Rig {
        app: App,
        log: CallLog,
        races: Arc<Mutex<Vec<Option<String>>>>,
    }

    fn rig(timeline: &str) -> Rig {
        rig_as(timeline, Profile::Sta2Classic)
    }

    fn rig_as(timeline: &str, profile: Profile) -> Rig {
        let db = db(profile);
        let source = ScriptedSource::from_json5(timeline, &db).unwrap();
        let (null, log) = NullAudio::new();
        let races = Arc::new(Mutex::new(Vec::new()));
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(0.1)))
            .configure_sets(Update, (GameSet::SimLink, GameSet::Audio).chain())
            .insert_non_send(Mixer::new(Box::new(null)))
            .add_plugins((crate::sim_link::SimLinkPlugin, AudioPlugin::default()))
            .insert_resource(Resolver(Box::new(Any(races.clone()))))
            .insert_resource(ContentRes(Arc::new(db)))
            .insert_resource(LocalPlayer(Some(PlayerId(0))))
            .insert_resource(SimLink::new(Box::new(source), Box::new(LocalRouter::new()), PlayerId(0)));
        app.update();
        app.update();
        log.drain();
        Rig { app, log, races }
    }

    impl Rig {
        /// One frame; the voice names played in it.
        fn frame(&mut self) -> Vec<String> {
            self.app.update();
            self.log
                .drain()
                .into_iter()
                .filter_map(|c| match c {
                    // SfxPlugin is part of AudioPlugin: leave its positional sounds out.
                    Call::Play { name, bus: Bus::Voice, at } => {
                        assert_eq!(at, None, "voices are non-positional");
                        Some(name)
                    }
                    _ => None,
                })
                .collect()
        }

        fn order(&mut self, units: &[u32], kind: OrderKind) {
            self.app.world_mut().write_message(OrderIssued { units: units.iter().map(|&u| EntityId(u)).collect(), kind, to: None });
        }

        fn select(&mut self, units: &[u32]) {
            self.app.world_mut().resource_mut::<Selection>().0 = units.iter().map(|&u| EntityId(u)).collect();
            self.app.world_mut().write_message(SelectionChanged);
        }

        /// Frames until `secs` have passed (0.1 s each), discarding the log.
        fn wait(&mut self, secs: f64) {
            for _ in 0..(secs / 0.1).ceil() as usize {
                self.frame();
            }
        }
    }

    const ALL_PROFILES: [Profile; 6] = [Profile::Native, Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];

    #[test]
    fn only_a_tender_assisting_a_friendly_ship_uses_its_target_voice() {
        // Scripted units default to zero hull. Keep one wreck for the negative case.
        let world = WORLD
            .replace("def: \"mute\"", "def: \"tender\"")
            .replace("rails:", "hull: 84, hull_now: 63, rails:")
            .replacen("hull_now: 63", "hull_now: 0", 1);
        for profile in Profile::ALL {
            for (speaker, target, assist) in [
                (3, 2, true),
                (3, 1, false),  // zero hull
                (3, 3, false),  // self
                (3, 4, false),  // station
                (3, 9, false),  // hostile
                (3, 42, false), // missing
                (2, 3, false),  // ordinary ship
            ] {
                let mut r = rig_as(&world, profile);
                r.order(&[speaker], OrderKind::RepairAt(EntityId(target)));
                let expected = if assist && profile.is_armada2() {
                    "HelpShip"
                } else {
                    CANNOT_REPAIR
                };
                assert_eq!(r.frame(), [expected], "{profile:?} {speaker} -> {target}");
            }
        }
    }

    #[test]
    fn order_topics_per_profile() {
        let ship = Speaker { station: false, has_shipyard: true };
        let t = |p, k, w| topic_for_order(p, k, w);
        for p in ALL_PROFILES {
            // A move says eventMove, never eventAcknowledge; forming up is a move.
            assert_eq!(t(p, OrderKind::Move, ship), Some(Line::Topic(VoiceTopic::Move)), "{p:?}");
            assert_eq!(t(p, OrderKind::Formation, ship), Some(Line::Topic(VoiceTopic::Move)));
            assert_eq!(t(p, OrderKind::Stop, ship), Some(Line::Topic(VoiceTopic::Stop)));
            assert_eq!(t(p, OrderKind::Attack, ship), Some(Line::Topic(VoiceTopic::Attack)));
            for k in [OrderKind::Build, OrderKind::Mine, OrderKind::Acknowledge] {
                assert_eq!(t(p, k, ship), Some(Line::Topic(VoiceTopic::Acknowledge)));
            }
            assert_eq!(t(p, OrderKind::Transport, ship), Some(Line::Topic(VoiceTopic::Transport)));
            assert_eq!(t(p, OrderKind::Transport, Speaker { station: true, ..ship }), None, "ships only");
            assert_eq!(t(p, OrderKind::Repair, ship), Some(Line::Topic(VoiceTopic::Repair)));
            assert_eq!(t(p, OrderKind::Repair, Speaker::default()), Some(Line::Computer(CANNOT_REPAIR)));
            assert_eq!(t(p, OrderKind::Alert(AlertState::Red), ship), Some(Line::Topic(VoiceTopic::RedAlert)));
            assert_eq!(t(p, OrderKind::Alert(AlertState::Green), ship), Some(Line::Topic(VoiceTopic::GreenAlert)));
            assert_eq!(t(p, OrderKind::Decommission, ship), Some(Line::Computer(SHIP_DECOMMISSION)));
            assert_eq!(t(p, OrderKind::Decommission, Speaker { station: true, ..ship }), Some(Line::Computer(STATION_DECOMMISSION)));
        }
        // Roots sends the super-repair order down the repair path; the others acknowledge it.
        assert_eq!(t(Profile::Fo4, OrderKind::PriorityRepair, Speaker::default()), Some(Line::Computer(CANNOT_REPAIR)));
        assert_eq!(t(Profile::FleetOps4, OrderKind::PriorityRepair, ship), Some(Line::Topic(VoiceTopic::Acknowledge)));
    }

    #[test]
    fn absent_unknown_and_known_slots_per_profile() {
        let d = voiced("d", &[(VoiceTopic::Select, "Sel"), (VoiceTopic::Stop, "UnknownStop"), (VoiceTopic::RepairTargetShip, "Rts"), (VoiceTopic::SelectCombat, "UnknownCombat"), (VoiceTopic::SelectEasyCombat, "Easy")]);
        let s = |p, t| slot(p, &d, t, &known);
        for p in ALL_PROFILES {
            assert_eq!(s(p, VoiceTopic::Select), Slot::Event("Sel".into()));
            assert_eq!(s(p, VoiceTopic::Stop), Slot::Silent, "an unknown name is the empty first event: {p:?}");
        }
        // Armada I does not read the repair-target keys; nor does any non-FO engine read the variants.
        assert_eq!(s(Profile::Sta1Classic, VoiceTopic::RepairTargetShip), Slot::Absent);
        assert_eq!(s(Profile::Sta2Classic, VoiceTopic::RepairTargetShip), Slot::Event("Rts".into()));
        assert_eq!(s(Profile::Sta2Classic, VoiceTopic::SelectEasyCombat), Slot::Absent);
        // An absent stock key: absent (alert fallback works) except under the 3.x hook.
        for p in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::FleetOps4, Profile::Fo4] {
            assert_eq!(s(p, VoiceTopic::RedAlert), Slot::Absent, "{p:?}");
        }
        assert_eq!(s(Profile::Fo3, VoiceTopic::RedAlert), Slot::Silent);
        // Combat variants: an unknown name says the stock topic's event in every FO hook; an
        // absent one is silent under 4.x and falls back to the stock topic under 3.x.
        for p in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            assert_eq!(s(p, VoiceTopic::SelectCombat), Slot::Event("Sel".into()), "{p:?}");
            assert_eq!(s(p, VoiceTopic::SelectEasyCombat), Slot::Event("Easy".into()));
        }
        assert_eq!(s(Profile::Fo4, VoiceTopic::SelectHardCombat), Slot::Absent);
        assert_eq!(s(Profile::FleetOps4, VoiceTopic::SelectHardCombat), Slot::Absent);
        assert_eq!(s(Profile::Fo3, VoiceTopic::SelectHardCombat), Slot::Event("Sel".into()));
    }

    #[test]
    fn alert_fallback_and_attack_without_fallback() {
        let d = voiced("d", &[(VoiceTopic::Acknowledge, "Ack"), (VoiceTopic::YellowAlert, "Yellow")]);
        let c = Combat::default();
        let say = |p, l| say(p, &d, l, &c, None, &known);
        for p in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::FleetOps4, Profile::Fo4] {
            assert_eq!(say(p, Line::Topic(VoiceTopic::RedAlert)).as_deref(), Some(COMPUTER_RED_ALERT), "{p:?}");
            assert_eq!(say(p, Line::Topic(VoiceTopic::YellowAlert)).as_deref(), Some("Yellow"));
        }
        assert_eq!(say(Profile::Fo3, Line::Topic(VoiceTopic::RedAlert)), None, "3.x: no advisor fallback");
        for p in ALL_PROFILES {
            assert_eq!(say(p, Line::Topic(VoiceTopic::Attack)), None, "no eventAttack: silent, not the acknowledge line");
            assert_eq!(say(p, Line::Topic(VoiceTopic::Move)), None, "no eventMove: silent, not the acknowledge line");
        }
    }

    #[test]
    fn fo_combat_variant_thresholds() {
        let at = |enemy: f32| Combat { enemies: 1, enemy_power: enemy, friendly_power: 50.0, since_combat: Some(0.0) };
        // Friendly 50 plus attackPower 50: ratio = enemy / 100.
        let sel = |c: &Combat| fo_variant(VoiceTopic::Select, c, 50.0, None);
        assert_eq!(sel(&at(59.0)), VoiceTopic::SelectEasyCombat);
        assert_eq!(sel(&at(60.0)), VoiceTopic::SelectCombat);
        assert_eq!(sel(&at(150.0)), VoiceTopic::SelectCombat);
        assert_eq!(sel(&at(151.0)), VoiceTopic::SelectHardCombat);
        let calm = |s| Combat { since_combat: Some(s), ..Combat::default() };
        assert_eq!(sel(&calm(59.0)), VoiceTopic::SelectAfterCombat);
        assert_eq!(sel(&calm(61.0)), VoiceTopic::Select);
        assert_eq!(sel(&Combat::default()), VoiceTopic::Select);
        // Flee: more than 500 units, and only with enemies around.
        let mv = |c: &Combat, d: f32| fo_variant(VoiceTopic::Move, c, 0.0, Some(d * d));
        assert_eq!(mv(&at(1.0), 501.0), VoiceTopic::MoveFleeCombat);
        assert_eq!(mv(&at(1.0), 499.0), VoiceTopic::Move);
        assert_eq!(mv(&calm(1.0), 501.0), VoiceTopic::Move);
        assert_eq!(fo_variant(VoiceTopic::Repair, &at(1.0), 0.0, None), VoiceTopic::RepairCombat);
        assert_eq!(fo_variant(VoiceTopic::Repair, &calm(1.0), 0.0, None), VoiceTopic::Repair);
        // Only the FO profiles choose variants.
        let d = voiced("d", &[(VoiceTopic::Select, "Sel"), (VoiceTopic::SelectAfterCombat, "After")]);
        assert_eq!(say(Profile::Fo4, &d, Line::Topic(VoiceTopic::Select), &calm(1.0), None, &known).as_deref(), Some("After"));
        assert_eq!(say(Profile::Sta2Classic, &d, Line::Topic(VoiceTopic::Select), &calm(1.0), None, &known).as_deref(), Some("Sel"));
    }

    #[test]
    fn armada_one_suppresses_the_same_topic_for_a_second() {
        let mut s = SameTopic::default();
        assert!(s.admit(0.0, VoiceTopic::Move));
        assert!(!s.admit(0.999, VoiceTopic::Move));
        assert!(s.admit(0.5, VoiceTopic::Stop), "another topic is said");
        assert!(s.admit(1.6, VoiceTopic::Stop));
        let mut r = rig_as(WORLD, Profile::Sta1Classic);
        r.order(&[1], OrderKind::Move);
        assert_eq!(r.frame(), ["CruiserMove"]);
        r.order(&[1], OrderKind::Move);
        assert!(r.frame().is_empty(), "the same topic within a second");
        r.wait(1.0);
        r.order(&[1], OrderKind::Move);
        assert_eq!(r.frame(), ["CruiserMove"]);
        // Armada II has no such rule.
        let mut r = rig(WORLD);
        r.order(&[1], OrderKind::Move);
        r.frame();
        r.order(&[1], OrderKind::Move);
        assert_eq!(r.frame(), ["CruiserMove"]);
    }

    #[test]
    fn orders_say_their_topic_and_the_first_unit_alone_speaks() {
        let mut r = rig(WORLD);
        r.order(&[1], OrderKind::Move);
        assert_eq!(r.frame(), ["CruiserMove"], "eventMove, not eventAcknowledge");
        r.order(&[1], OrderKind::Build);
        assert_eq!(r.frame(), ["CruiserAck"]);
        r.order(&[2], OrderKind::Attack);
        assert_eq!(r.frame(), ["WarbirdAttack"]);
        r.order(&[1], OrderKind::Attack);
        assert!(r.frame().is_empty(), "no eventAttack: silent");
        // The first unit speaks; a first unit without a line silences the order.
        r.order(&[3, 2, 1], OrderKind::Move);
        assert!(r.frame().is_empty(), "no fall-through to the next unit");
        r.order(&[2, 1], OrderKind::Move);
        assert_eq!(r.frame(), ["WarbirdMove"]);
        r.order(&[1], OrderKind::Stop);
        assert!(r.frame().is_empty(), "no eventStop key");
        // An alert without its key: the advisor line.
        r.order(&[1], OrderKind::Alert(AlertState::Red));
        assert_eq!(r.frame(), [COMPUTER_RED_ALERT]);
    }

    #[test]
    fn select_speaks_for_the_first_own_unit_only() {
        let mut r = rig(WORLD);
        r.select(&[1]);
        assert_eq!(r.frame(), ["CruiserSelect"]);
        r.select(&[3, 2]);
        assert!(r.frame().is_empty(), "the first selected unit has no line: nobody speaks");
        r.select(&[9, 2]);
        assert_eq!(r.frame(), ["WarbirdSelect"], "an enemy in the selection does not speak");
    }

    /// Event voices are dropped, not queued, while a script's message or music plays.
    #[test]
    fn unit_voices_are_dropped_while_a_script_stream_plays() {
        let mut r = rig(WORLD);
        let mut sounds = crate::ui::presentation::ScriptSounds::default();
        sounds.start_for_test(7);
        r.app.world_mut().insert_resource(sounds);
        r.order(&[1], OrderKind::Move);
        assert!(r.frame().is_empty(), "silent while a script stream plays");
        r.wait(2.0);
        // Not replayed after it: the stream ends, the next order speaks.
        r.app.world_mut().insert_resource(crate::ui::presentation::ScriptSounds::default());
        r.wait(1.0);
        assert!(r.frame().is_empty(), "the dropped order is not queued for afterwards");
        r.order(&[1], OrderKind::Move);
        assert_eq!(r.frame(), ["CruiserMove"]);
    }

    #[test]
    fn nothing_announces_during_a_cineractive_and_nothing_is_replayed_after() {
        let hit = |at: u32, target: u32| format!("{{ at: {at}, event: {{ Hit: {{ target: {target}, by: 9, weapon: 0, facing: 0, shield: 0, hull: 5, at: {{ x: 0, y: 0, z: 0 }} }} }} }}");
        let tl = format!(
            r#"{{ units: [
                {{ id: 1, def: "cruiser", owner: 0, rails: [{{ at: 0, pos: {{ x: 0, y: 0, z: 0 }} }}] }},
                {{ id: 4, def: "base", owner: 0, rails: [{{ at: 0, pos: {{ x: 30, y: 0, z: 0 }} }}] }},
                {{ id: 9, def: "warbird", owner: 1, rails: [{{ at: 0, pos: {{ x: 500, y: 0, z: 0 }} }}] }},
              ], events: [{}, {}] }}"#,
            hit(20, 4),
            hit(200, 1)
        );
        let mut r = rig(&tl);
        r.app.world_mut().insert_resource(crate::ui::presentation::CineractiveState { on: true, skippable: false });
        // The start edge cuts a speech line still playing: one stop of the voice bus, once.
        r.app.update();
        let stops = r.log.drain().into_iter().filter(|c| matches!(c, Call::StopBus { bus: Bus::Voice })).count();
        assert_eq!(stops, 1, "the voice bus is cut once when the cutscene starts");
        // An order and a selection during the cutscene are as silent as the hit at tick 20.
        r.order(&[1], OrderKind::Move);
        r.select(&[1]);
        let mut during = Vec::new();
        for _ in 0..40 {
            during.extend(r.frame());
        }
        assert!(during.is_empty(), "no announcement or acknowledgement in a cineractive: {during:?}");
        // A scripted line takes the presentation path (UI bus) and is not gated here.
        r.app.world_mut().write_message(PlaySound { name: "Narration".into(), at: None, bus: Bus::Ui });
        r.app.update();
        assert!(r.log.drain().iter().any(|c| matches!(c, Call::Play { name, .. } if name == "Narration")));
        // Control returns: the dropped base alert is not replayed, a new event announces.
        r.app.world_mut().resource_mut::<crate::ui::presentation::CineractiveState>().on = false;
        let mut after = Vec::new();
        for _ in 0..150 {
            after.extend(r.frame());
        }
        assert_eq!(after, ["EnemyEngaged"], "only the hit after the cineractive announces");
    }

    #[test]
    fn under_attack_alerts_by_kind_and_trigger_interval() {
        let tl = r#"{ units: [
            { id: 1, def: "cruiser", owner: 0, rails: [{ at: 0, pos: { x: 0, y: 0, z: 0 } }] },
            { id: 4, def: "base", owner: 0, rails: [{ at: 0, pos: { x: 30, y: 0, z: 0 } }] },
            { id: 9, def: "warbird", owner: 1, rails: [{ at: 0, pos: { x: 500, y: 0, z: 0 } }] },
          ],
          events: [
            { at: 20, event: { Hit: { target: 4, by: 9, weapon: 0, facing: 0, shield: 0, hull: 5, at: { x: 30, y: 0, z: 0 } } } },
            { at: 20, event: { Hit: { target: 1, by: 9, weapon: 0, facing: 0, shield: 0, hull: 5, at: { x: 0, y: 0, z: 0 } } } },
            { at: 21, event: { Hit: { target: 4, by: 9, weapon: 0, facing: 0, shield: 0, hull: 5, at: { x: 30, y: 0, z: 0 } } } },
            { at: 21, event: { Hit: { target: 9, by: 1, weapon: 0, facing: 0, shield: 0, hull: 5, at: { x: 500, y: 0, z: 0 } } } },
          ] }"#;
        let mut r = rig(tl);
        let mut all = Vec::new();
        for _ in 0..40 {
            all.extend(r.frame());
        }
        // Each alert once: the second waits for the first (priority 1), the repeat is inside its interval.
        assert_eq!(all, ["BaseUnderAttack", "EnemyEngaged"]);
    }

    #[test]
    fn a_cloak_state_change_says_the_craft_line_once_for_the_local_players_craft_only() {
        for profile in ALL_PROFILES {
            let mut r = rig_as(r#"{ units: [
                { id: 1, def: "cruiser", owner: 0, rails: [{ at: 0, pos: { x: 0, y: 0, z: 0 } }] },
                { id: 3, def: "mute", owner: 0, rails: [{ at: 0, pos: { x: 20, y: 0, z: 0 } }] },
                { id: 4, def: "base", owner: 0, rails: [{ at: 0, pos: { x: 30, y: 0, z: 0 } }] },
                { id: 9, def: "warbird", owner: 1, rails: [{ at: 0, pos: { x: 500, y: 0, z: 0 } }] },
              ], events: [
                { at: 20, event: { CloakStarted: { id: 1, on: true, weapon: 0, ticks: 30 } } },
                { at: 21, event: { CloakStarted: { id: 9, on: true, weapon: 0, ticks: 30 } } },
                { at: 23, event: { CloakStarted: { id: 3, on: true, weapon: 0, ticks: 30 } } },
                { at: 50, event: { CloakChanged: { id: 1, on: true } } },
                { at: 80, event: { CloakStarted: { id: 1, on: false, weapon: 0, ticks: 30 } } },
              ] }"#, profile);
            let mut all = Vec::new();
            for _ in 0..60 {
                all.extend(r.frame());
            }
            // The enemy and a craft without the key say nothing; the completion says nothing.
            assert_eq!(all, ["CruiserCloak", "CruiserUncloak"], "{profile:?}");
        }
    }

    #[test]
    fn the_nebula_lines_are_said_for_the_local_players_craft_only() {
        let mut r = rig(r#"{ units: [
            { id: 1, def: "cruiser", owner: 0, rails: [{ at: 0, pos: { x: 0, y: 0, z: 0 } }] },
            { id: 3, def: "mute", owner: 0, rails: [{ at: 0, pos: { x: 20, y: 0, z: 0 } }] },
            { id: 9, def: "warbird", owner: 1, rails: [{ at: 0, pos: { x: 500, y: 0, z: 0 } }] },
          ], events: [
            { at: 20, event: { NebulaEntered: { id: 1 } } },
            { at: 21, event: { NebulaEntered: { id: 9 } } },
            { at: 30, event: { NebulaWarning: { id: 3 } } },
            { at: 40, event: { NebulaWarning: { id: 9 } } },
          ] }"#);
        let mut all = Vec::new();
        for _ in 0..60 {
            all.extend(r.frame());
        }
        // The enemy craft say nothing; a craft with no voice keys still has the computer's line.
        assert_eq!(all, [ENTERING_DANGEROUS_NEBULA, NEBULA_DEATH_IMMINENT]);
    }

    #[test]
    fn a_station_with_the_cloak_key_speaks_too() {
        let mut r = rig(r#"{ units: [
            { id: 4, def: "base", owner: 0, rails: [{ at: 0, pos: { x: 30, y: 0, z: 0 } }] },
          ], events: [
            { at: 20, event: { CloakStarted: { id: 4, on: true, weapon: 0, ticks: 30 } } },
            { at: 50, event: { CloakStarted: { id: 4, on: false, weapon: 0, ticks: 30 } } },
          ] }"#);
        let mut all = Vec::new();
        for _ in 0..40 {
            all.extend(r.frame());
        }
        assert_eq!(all, ["BaseCloak"], "the engage line only: the station names no disengage line");
    }

    #[test]
    fn a_shared_helper_unit_first_does_not_make_the_player_borg() {
        // Roots' loadouts put `all_ai_pod` (race borg) first for every race.
        let r = rig(r#"{ units: [
            { id: 1, def: "pod", owner: 0, rails: [{ at: 0, pos: { x: 0, y: 0, z: 0 } }] },
            { id: 2, def: "base", owner: 0, rails: [{ at: 0, pos: { x: 10, y: 0, z: 0 } }] },
            { id: 3, def: "cruiser", owner: 0, rails: [{ at: 0, pos: { x: 20, y: 0, z: 0 } }] },
            { id: 9, def: "warbird", owner: 1, rails: [{ at: 0, pos: { x: 500, y: 0, z: 0 } }] },
          ], events: [] }"#);
        assert_eq!(*r.races.lock().unwrap(), [Some("federation".to_owned())]);
    }

    #[test]
    fn the_chosen_race_wins_over_the_units_and_enemies_do_not_speak() {
        let mut r = rig(WORLD);
        // Federation (the units say so); the player chose Romulan.
        r.app.world_mut().insert_resource(crate::game::LocalRace { name: "romulan".into(), interface: None, interface_sprites: None, music: Vec::new(), sprites_override_global: false });
        r.frame();
        assert_eq!(*r.races.lock().unwrap(), [Some("federation".to_owned()), Some("romulan".to_owned())]);
        // An enemy warbird being selected is silent; an own unit speaks.
        r.select(&[9]);
        assert!(r.frame().is_empty(), "selecting an enemy unit plays no voice");
        r.wait(1.0);
        r.select(&[1]);
        assert_eq!(r.frame(), ["CruiserSelect"]);
    }

    #[test]
    fn race_follows_the_local_players_units() {
        let r = rig(WORLD);
        // Unit 1 (first owned) is a federation cruiser.
        assert_eq!(*r.races.lock().unwrap(), [Some("federation".to_owned())]);
    }
}
