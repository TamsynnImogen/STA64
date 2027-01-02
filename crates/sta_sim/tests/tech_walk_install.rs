//! Install-gated: every playable race of each installed game walks its skirmish tech tree in a real match, and what
//! the tree offers can be ordered and built. What an owned object turns into by itself counts as held, so nothing
//! stays locked behind it.

use std::collections::BTreeSet;
use std::sync::Arc;

use sta_content::race::skirmish_races;
use sta_content::techtree::Unmet;
use sta_content::{Availability, ContentDb, OdfIndex, Owned, Races, UnitDef};
use sta_core::{ContentKey, EntityId, Fixed, PlayerId, TeamId, Vec3};
use sta_sim::command::{BuildQueueEdit, Command, CommandKind, Edit, Order};
use sta_sim::production::view::ResearchBlock;
use sta_sim::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use sta_sim::world::EntityKind;
use sta_sim::{Sim, SimEvent, WorldSource};
use sta_testkit::Kind;

const ME: PlayerId = PlayerId(0);
/// Long enough for a construction ship's flight to a site next to it.
const PATIENCE: u32 = 6_000;
/// A hand-over after the object is done: the longest instant delay in use is well below it.
const SETTLE: u32 = 120;

fn items(db: &ContentDb, def: &UnitDef) -> Vec<ContentKey> {
    let mut keys: Vec<_> = def.build.list.iter().map(|item| item.key)
        .chain(def.research_build.iter().filter_map(|line| line.primary))
        .filter(|&key| db.unit(key).is_some()).collect();
    keys.dedup();
    keys
}

struct Walk<'a> {
    db: &'a Arc<ContentDb>,
    race: &'a str,
    sim: Sim,
    seq: u32,
}

impl Walk<'_> {
    fn held(&self) -> Vec<(EntityId, ContentKey, Vec3)> {
        self.sim.view().units.iter().filter(|u| u.owner == ME && u.progress.is_none()).map(|u| (u.id, u.def, u.pos)).collect()
    }

    fn owned(&self) -> Owned {
        self.held().iter().fold(Owned::new(self.race), |owned, &(_, def, _)| owned.with(self.db.name(def).unwrap(), 1))
    }

    /// One builder of each class with the answer of the tree for each of its items.
    fn offers(&self) -> Vec<(EntityId, ContentKey, Vec3, ContentKey, Availability)> {
        let (tree, owned) = (self.db.tech_tree().unwrap(), self.owned());
        let mut seen = BTreeSet::new();
        let mut out = Vec::new();
        for (id, class, pos) in self.held() {
            let def = self.db.unit(class).unwrap();
            if !seen.insert(class) { continue }
            for what in items(self.db, def) {
                // The owner or allied race an item asks for is no matter of the tree.
                if !sta_sim::tech::build_races_in_view(&self.sim.view(), ME, self.db.unit(what).unwrap()) { continue }
                out.push((id, class, pos, what, tree.availability_for_builder(self.db, self.db.name(what).unwrap(), &def.odf, &owned, false)));
            }
        }
        out
    }

    fn edit(&mut self, edit: Edit) -> Command {
        self.seq += 1;
        Command { player: PlayerId::BENCH, seq: self.seq, kind: CommandKind::Edit(edit) }
    }

    /// Orders `what` and waits for it. False when every site was refused.
    fn build(&mut self, builder: EntityId, class: ContentKey, pos: Vec3, what: ContentKey) -> bool {
        let needs_site = EntityKind::build_requires_site(self.db.unit(class).unwrap(), self.db.unit(what).unwrap());
        for k in 1..(if needs_site { 60 } else { 2 }) {
            let at = Vec3 { x: pos.x + Fixed::from_int(600 * (k % 6 - 3)), y: Fixed::ZERO, z: pos.z + Fixed::from_int(700 * (k / 6 + 1)) };
            let mut commands: Vec<_> = (0..6).map(|slot| self.edit(Edit::Cargo(ME, slot, Fixed::from_int(30_000)))).collect();
            self.seq += 1;
            commands.push(Command { player: ME, seq: self.seq, kind: CommandKind::Order(Order::Build { builder, what, at: needs_site.then_some(at) }) });
            if self.sim.step(&commands).events.iter().any(|e| matches!(e, SimEvent::Rejected { player, .. } if *player == ME)) { continue }
            for _ in 0..PATIENCE {
                // A finished job at once; refused while the builder is still on its way.
                let complete = self.edit(Edit::BuildQueue(builder, BuildQueueEdit::Complete));
                let done = self.sim.step(&[complete]).events.iter()
                    .any(|e| matches!(e, SimEvent::Built { id, .. } if self.sim.unit(*id).is_some_and(|u| u.def == what)));
                if done {
                    for _ in 0..SETTLE { self.sim.step(&[]); }
                    return true;
                }
            }
        }
        false
    }

    /// Whether an order for `what` can fail for its place and not for the tree: no clear site on this small map, no free
    /// research slot, or an upgrade that makes no object.
    fn may_lack_a_place(&self, builder: EntityId, class: ContentKey, what: ContentKey) -> bool {
        let (def, product) = (self.db.unit(class).unwrap(), self.db.unit(what).unwrap());
        EntityKind::build_requires_site(def, product) || product.a1_officer_upgrade_gain.is_some()
            || self.sim.production_view().iter().find(|row| row.builder == builder).and_then(|row| row.research.as_ref())
                .is_some_and(|research| research.unavailable.iter().any(|(key, block)| *key == what && *block == ResearchBlock::NoSlot))
    }

    /// The classes the held objects turn into by themselves.
    fn handed_on(&self) -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        for (_, class, _) in self.held() {
            let def = self.db.unit(class).unwrap();
            for rule in def.hardpoints.iter().filter_map(|h| self.db.weapon(h.weapon.key)?.replace.as_ref()).filter(|r| r.instant[0] && r.mode == 2) {
                let chosen = rule.entries.iter().find(|e| e.condition.as_deref().is_none_or(|c| c.eq_ignore_ascii_case(&def.odf)));
                out.extend(chosen.into_iter().flat_map(|e| &e.classes).map(|c| c.odf.to_lowercase()));
            }
        }
        out
    }
}

#[test]
fn every_race_can_build_what_its_tree_offers() {
    for kind in Kind::ANY {
        let Some(found) = sta_testkit::install_with_mod(kind) else { continue };
        let Some(vfs) = found.mount() else { continue };
        let (index, _) = OdfIndex::build(&vfs);
        let (db, _) = ContentDb::load(&vfs, &index).unwrap();
        let db = Arc::new(db.with_tech_level_tree(&vfs, &index, 0).0.unwrap_or(db));
        let (races, _) = Races::load(&vfs, &index);
        let playable = skirmish_races(&races, &db);
        assert!(!playable.is_empty(), "{kind:?}: no playable race");
        for race in &playable {
            let seat = |id: u8| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: race.clone(), control: Control::Human };
            let mut map = sta_content::fake::two_bases();
            map.regions.clear();
            map.objects.clear();
            for (i, start) in map.starts.iter_mut().enumerate() {
                start.pos.x = Fixed::from_int(if i == 0 { -4_000 } else { 4_000 });
            }
            let setup = GameSetup { seed: 7, map: Arc::new(map), content: db.clone(), players: vec![seat(0), seat(1)], options: GameOptions::default() };
            let mut walk = Walk { db: &db, race, sim: Sim::from_setup_with_starts(&setup, &races).0, seq: 0 };
            for _ in 0..SETTLE { walk.sim.step(&[]); }
            let (mut tried, mut placeless) = (BTreeSet::new(), 0);
            // Everything but ships that build nothing; those only matter for a match, not for the tree.
            while let Some((builder, class, pos, what, _)) = walk.offers().into_iter().find(|(_, _, _, what, answer)| {
                let def = db.unit(*what).unwrap();
                answer.is_available() && !tried.contains(what)
                    && (def.movement.max_speed <= Fixed::ZERO || !def.build.list.is_empty())
            }) {
                tried.insert(what);
                if !walk.build(builder, class, pos, what) {
                    assert!(walk.may_lack_a_place(builder, class, what), "{kind:?} {race}: the tree offers item {} but it is not built", tried.len());
                    placeless += 1;
                }
            }
            let handed_on = walk.handed_on();
            let stuck = walk.offers().into_iter().filter(|(_, _, _, what, answer)| !tried.contains(what) && matches!(answer, Availability::Locked { unmet, .. }
                if unmet.iter().any(|u| matches!(u, Unmet::Missing(name) if handed_on.contains(&name.to_lowercase()))))).count();
            eprintln!("{kind:?} {race}: {} ordered, {placeless} without a place, {stuck} stuck", tried.len());
            assert_eq!(stuck, 0, "{kind:?} {race}: items wait for what a held object should have become");
        }
    }
}
