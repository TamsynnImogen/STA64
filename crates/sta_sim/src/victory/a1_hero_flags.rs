//! The transferable named flags created by Armada I mission scripts.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use sta_content::{ContentDb, Profile};
use sta_core::{ContentKey, EntityId, Fixed, PlayerId};

use super::Objectives;
use crate::relations::Diplomacy;
use crate::view::{Relation, UnitFlags, UnitView, WorldView};
use crate::world::{Entities, Entity, EntityKind, Fnv};
use crate::Sim;

pub const MAX_NAME_BYTES: usize = 255;
const SAME_TEAM: u32 = 1 << 0;
const ALLY: u32 = 1 << 1;
const ENEMY: u32 = 1 << 2;
const NEUTRAL: u32 = 1 << 3;
const ODF: u32 = 1 << 4;
const HANDLE: u32 = 1 << 5;
const REQUIRED_SHIFT: u32 = 6;
const STANCES: u32 = SAME_TEAM | ALLY | ENEMY | NEUTRAL;
const LOCKED: u32 = 1 << 10;
const TRANSPORT_RANGE: Fixed = Fixed::from_int(300);

/// Optional authored recipient accompanying a restriction mask.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Recipient {
    Odf(ContentKey),
    Handle(EntityId),
}

/// Script changes to a named flag. The ordinary player order has its own gate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Edit {
    Create { id: u32, carrier: EntityId, name: String },
    Restrict { id: u32, mask: u32, recipient: Option<Recipient> },
    Clear { id: u32 },
    Transfer { id: u32, destination: EntityId },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Flag {
    pub id: u32,
    pub name: String,
    pub carrier: Option<EntityId>,
    // A scripted transfer or creation may overwrite the destination's active
    // slot. The earlier flag still reports its carrier to the script.
    pub attached: bool,
    mask: u32,
    odfs: BTreeSet<ContentKey>,
    handles: BTreeSet<EntityId>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct View {
    pub flags: Vec<Flag>,
    pub holograms: Vec<(EntityId, PlayerId)>,
}

impl View {
    pub fn flag(&self, id: u32) -> Option<&Flag> {
        index(&self.flags, id).map(|i| &self.flags[i])
    }

    pub fn can_arm(&self, unit: EntityId) -> bool {
        attached(&self.flags, unit).is_some_and(|flag| flag.mask & LOCKED == 0)
    }
}

fn index(flags: &[Flag], id: u32) -> Option<usize> {
    flags.binary_search_by_key(&id, |flag| flag.id).ok()
}

fn attached(flags: &[Flag], carrier: EntityId) -> Option<&Flag> {
    flags.iter().find(|flag| flag.attached && flag.carrier == Some(carrier))
}

/// The UI and sim call the same range, shield and authored restriction checks.
fn can_transfer(flag: &Flag, source: &UnitView, target: &UnitView, real_relation: Relation,
    hologram: Option<PlayerId>, target_occupied: bool,
) -> bool {
    if target_occupied || flag.mask & LOCKED != 0 || source.id == target.id {
        return false;
    }
    let distance = crate::combat::ordnance_motion::length(crate::combat::ordnance_motion::difference(source.pos, target.pos));
    if distance > TRANSPORT_RANGE {
        return false;
    }
    let same_team = source.owner == target.owner;
    // A timed hologram supplies the friend/enemy exceptions, while the
    // neutral test always uses the carrier's ordinary directional stance.
    let (ally, enemy) = match hologram {
        Some(team) if team == target.owner => (true, false),
        Some(_) if same_team => (false, true),
        _ => (real_relation == Relation::Ally, real_relation == Relation::Enemy),
    };
    if enemy && target.shields.iter().any(|pool| pool[0] > Fixed::ZERO) {
        return false;
    }
    if flag.mask == 0 {
        return true;
    }
    let matched = (u32::from(same_team) * SAME_TEAM) | (u32::from(ally) * ALLY)
        | (u32::from(enemy) * ENEMY) | (u32::from(real_relation == Relation::Neutral) * NEUTRAL);
    let required = (flag.mask >> REQUIRED_SHIFT) & STANCES;
    if matched & required != required {
        return false;
    }
    let allowed = matched | (u32::from(flag.odfs.contains(&target.def)) * ODF)
        | (u32::from(flag.handles.contains(&target.id)) * HANDLE);
    flag.mask & allowed != 0
}

/// Whether a player's order moves such a flag to another carrier. The pointer and the order ask the same.
fn players_move_hero_flags(profile: Profile) -> bool {
    match profile {
        // Read from the executable, static.
        Profile::Sta1Classic => true,
        // Not opened yet: `docs/todo/mission-mod-api-actions.md`.
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => false,
        // Ours.
        Profile::Native => false,
    }
}

/// Whether an owned, selected carrier can transfer to the cursor's unit.
pub fn valid_target(view: &WorldView, db: &ContentDb, owner: PlayerId, source: EntityId, target: EntityId) -> bool {
    if !players_move_hero_flags(db.profile()) {
        return false;
    }
    let (Some(flag), Some(source), Some(target)) = (attached(&view.a1_hero_flags.flags, source), view.unit(source), view.unit(target)) else {
        return false;
    };
    let live = |unit: &UnitView| unit.hull[0] > Fixed::ZERO && !unit.flags.contains(UnitFlags::DYING)
        && db.unit(unit.def).is_some_and(|def| matches!(EntityKind::of_def(def), EntityKind::Craft | EntityKind::Station));
    if source.owner != owner || !live(source) || !live(target) {
        return false;
    }
    let as_target = view.perceived_owner(target.id).unwrap_or(target.owner);
    let relation = if owner == as_target { Relation::Ally } else {
        view.player(owner).and_then(|p| p.relations.iter().find(|row| row.0 == as_target))
            .map_or(Relation::Neutral, |row| row.1)
    };
    let hologram = view.a1_hero_flags.holograms.iter().find_map(|&(id, team)| (id == source.id).then_some(team));
    can_transfer(flag, source, target, relation, hologram, attached(&view.a1_hero_flags.flags, target.id).is_some())
}

fn live_carrier(unit: &Entity) -> bool {
    matches!(unit.kind, EntityKind::Craft | EntityKind::Station) && unit.hull[0] > Fixed::ZERO
        && !unit.flags.contains(UnitFlags::DYING)
}

pub(crate) fn valid(flags: &[Flag], units: &Entities, db: Option<&ContentDb>) -> bool {
    let mut slots = BTreeSet::new();
    flags.windows(2).all(|pair| pair[0].id < pair[1].id) && flags.iter().all(|flag| {
        flag.id > 0 && flag.name.len() <= MAX_NAME_BYTES
            && flag.carrier.is_none_or(|id| units.get(id).is_some_and(|unit|
                matches!(unit.kind, EntityKind::Craft | EntityKind::Station)))
            && (!flag.attached || flag.carrier.is_some_and(|id| slots.insert(id)))
            && flag.odfs.iter().all(|&key| db.and_then(|db| db.unit(key)).is_some())
    })
}

impl Objectives {
    fn clear_a1_hero_attachment(&mut self, unit: EntityId) {
        if let Some(flag) = self.a1_hero_flags.iter_mut().find(|flag| flag.carrier == Some(unit) && flag.attached) {
            flag.attached = false;
        }
    }

    fn reassign_a1_hero_flag(&mut self, index: usize, target: EntityId) {
        if let Some(source) = self.a1_hero_flags[index].carrier {
            self.clear_a1_hero_attachment(source);
        }
        self.clear_a1_hero_attachment(target);
        let flag = &mut self.a1_hero_flags[index];
        flag.carrier = Some(target);
        flag.attached = true;
    }

    pub(crate) fn detach_a1_hero_flags(&mut self, unit: EntityId) {
        for flag in self.a1_hero_flags.iter_mut().filter(|flag| flag.carrier == Some(unit)) {
            flag.carrier = None;
            flag.attached = false;
        }
    }

    pub(super) fn hash_a1_hero_flags(&self, hash: &mut Fnv) {
        if !self.a1_hero_flags.is_empty() {
            hash.str("armada-one-hero-flags");
            let bytes = postcard::to_allocvec(&self.a1_hero_flags).expect("hero flags serialize");
            hash.u64(bytes.len() as u64);
            for chunk in bytes.chunks(8) {
                let mut value = [0; 8];
                value[..chunk.len()].copy_from_slice(chunk);
                hash.u64(u64::from_le_bytes(value));
            }
        }
    }
}

impl Sim {
    pub(crate) fn edit_a1_hero_flag(&mut self, edit: &Edit) -> bool {
        match *edit {
            Edit::Create { id, carrier, ref name } => {
                if id == 0 || self.objectives.a1_hero_flags.last().is_some_and(|flag| flag.id >= id)
                    || name.len() > MAX_NAME_BYTES || !self.units.get(carrier).is_some_and(live_carrier)
                {
                    return false;
                }
                self.objectives.clear_a1_hero_attachment(carrier);
                self.objectives.a1_hero_flags.push(Flag { id, name: name.clone(), carrier: Some(carrier), attached: true,
                    mask: 0, odfs: BTreeSet::new(), handles: BTreeSet::new() });
                true
            }
            Edit::Restrict { id, mask, recipient } => {
                if let Some(Recipient::Odf(key)) = recipient && self.content.as_deref().and_then(|db| db.unit(key)).is_none() {
                    return false;
                }
                let Some(index) = index(&self.objectives.a1_hero_flags, id) else { return false };
                let flag = &mut self.objectives.a1_hero_flags[index];
                flag.mask |= mask;
                match recipient {
                    Some(Recipient::Odf(key)) => { flag.odfs.insert(key); }
                    Some(Recipient::Handle(key)) => { flag.handles.insert(key); }
                    None => {}
                }
                true
            }
            Edit::Clear { id } => {
                let Some(index) = index(&self.objectives.a1_hero_flags, id) else { return false };
                let flag = &mut self.objectives.a1_hero_flags[index];
                flag.mask = 0;
                flag.odfs.clear();
                flag.handles.clear();
                true
            }
            Edit::Transfer { id, destination } => {
                let Some(index) = index(&self.objectives.a1_hero_flags, id) else { return false };
                let flag = &self.objectives.a1_hero_flags[index];
                if !flag.carrier.and_then(|id| self.units.get(id)).is_some_and(live_carrier)
                    || !self.units.get(destination).is_some_and(live_carrier)
                {
                    return false;
                }
                self.objectives.reassign_a1_hero_flag(index, destination);
                true
            }
        }
    }

    pub(crate) fn transport_a1_hero_flag(&mut self, owner: PlayerId, carrier: EntityId, destination: EntityId) -> bool {
        if !owner.is_player() || !self.content.as_deref().is_some_and(|db| players_move_hero_flags(db.profile())) {
            return false;
        }
        let Some(flag) = attached(&self.objectives.a1_hero_flags, carrier) else { return false };
        let Some(source) = self.units.get(carrier).filter(|unit| unit.owner == owner && live_carrier(unit)) else { return false };
        let Some(target) = self.units.get(destination).filter(|unit| live_carrier(unit)) else { return false };
        let dip = Diplomacy::new(&self.players, &self.relations);
        let relation = dip.view(owner, self.perceived_owner(destination).unwrap_or(target.owner));
        let holo = self.specials.holographic_team(carrier, self.clock);
        if !can_transfer(flag, &source.view(), &target.view(), relation, holo, attached(&self.objectives.a1_hero_flags, destination).is_some()) {
            return false;
        }
        let index = index(&self.objectives.a1_hero_flags, flag.id).expect("selected hero flag is in the roster");
        self.objectives.reassign_a1_hero_flag(index, destination);
        true
    }

    pub(crate) fn a1_hero_flags_view(&self) -> View {
        let holograms = self.objectives.a1_hero_flags.iter().filter_map(|flag| {
            let carrier = flag.carrier.filter(|_| flag.attached)?;
            Some((carrier, self.specials.holographic_team(carrier, self.clock)?))
        }).collect();
        View { flags: self.objectives.a1_hero_flags.clone(), holograms }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use sta_content::{MapDef, UnitDef};
    use sta_core::{TeamId, Vec3};

    use super::*;
    use crate::command::{Command, CommandKind, Edit as SimEdit, Order, Subsystem};
    use crate::setup::{Control, GameSetup, PlayerSetup};
    use crate::WorldSource;

    #[test]
    fn only_armada_one_players_move_hero_flags() {
        let games: Vec<Profile> = Profile::ALL.into_iter().filter(|&p| players_move_hero_flags(p)).collect();
        assert_eq!(games, [Profile::Sta1Classic]);
    }

    #[test]
    fn transport_checks_ownership_shields_range_and_saved_flag_restrictions() {
        let mut craft = UnitDef::new("craft", "craft");
        craft.hull = Fixed::from_int(100);
        craft.shields.max = Fixed::from_int(20);
        let db = Arc::new(ContentDb::builder().profile(Profile::Sta1Classic).unit(craft).build().unwrap());
        let mut sim = Sim::from_setup(&GameSetup {
            seed: 8, map: Arc::new(MapDef::empty()), content: db.clone(), options: Default::default(),
            players: [0, 1].map(|p| PlayerSetup { id: PlayerId(p), team: TeamId(p),
                control: Control::Human, race: String::new() }).into(),
        });
        let key = db.key("craft").unwrap();
        let ahead = (Fixed::ZERO, Fixed::ONE);
        let source = sim.spawn_def(key, PlayerId(0), Vec3::ZERO, ahead).unwrap();
        let target = sim.spawn_def(key, PlayerId(1), Vec3::from_f32([180.0, 241.0, 0.0]), ahead).unwrap();
        let ally = sim.spawn_def(key, PlayerId(0), Vec3::from_f32([0.0, 0.0, 80.0]), ahead).unwrap();
        let edit = |seq, edit| Command { player: PlayerId::SCRIPT, seq, kind: CommandKind::Edit(edit) };
        let flag = |seq, value| edit(seq, SimEdit::A1HeroFlag(value));
        let order = |owner, destination| Command { player: PlayerId(owner), seq: 0,
            kind: CommandKind::Order(Order::TransportHero { source, destination }) };
        sim.step(&[
            flag(0, Edit::Create { id: 1, carrier: source, name: "Envoy".into() }),
            flag(1, Edit::Restrict { id: 1, mask: HANDLE | LOCKED, recipient: Some(Recipient::Handle(target)) }),
            flag(2, Edit::Create { id: 2, carrier: ally, name: "Ambassador".into() }),
        ]);
        assert!(!sim.view().a1_hero_flags.can_arm(source));
        assert!(sim.step(&[order(0, target)]).events.iter().any(|e| matches!(e, crate::SimEvent::Rejected { .. })));
        sim.step(&[
            flag(3, Edit::Clear { id: 1 }),
            flag(4, Edit::Restrict { id: 1, mask: HANDLE | (ENEMY << REQUIRED_SHIFT), recipient: Some(Recipient::Handle(target)) }),
        ]);
        assert!(!valid_target(&sim.view(), &db, PlayerId(0), source, ally));
        // The switched-off generator keeps the shot-down shields from coming back.
        sim.units.get_mut(target).unwrap().shields.now.fill(Fixed::ZERO);
        sim.step(&[edit(5, SimEdit::Subsystem(target, Subsystem::Shields, false))]);
        assert!(!valid_target(&sim.view(), &db, PlayerId(0), source, target), "altitude still puts the target beyond reach");
        sim.step(&[edit(6, SimEdit::Position(target, Vec3::from_f32([180.0, 240.0, 0.0])))]);
        assert!(valid_target(&sim.view(), &db, PlayerId(0), source, target));
        assert!(!valid_target(&sim.view(), &db, PlayerId(1), source, target));
        assert!(sim.step(&[order(1, target)]).events.iter().any(|e| matches!(e, crate::SimEvent::Rejected { .. })));
        let mut restored = Sim::from_snapshot(&sim.snapshot(), Some(db)).unwrap();
        sim.step(&[order(0, target)]);
        restored.step(&[order(0, target)]);
        assert_eq!(sim.view().a1_hero_flags.flag(1).unwrap().carrier, Some(target));
        assert!(!sim.view().a1_hero_flags.can_arm(source));
        assert_eq!(sim.snapshot(), restored.snapshot());
        assert!(sim.despawn(target, None));
        assert_eq!(sim.view().a1_hero_flags.flag(1).unwrap().carrier, None);
    }
}
