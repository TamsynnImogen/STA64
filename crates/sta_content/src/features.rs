//! Rule profiles and feature switches (S5). Seam types; CON-05 writes the
//! profile detection and the per-profile defaults table.

/// Which rule set the mounted content follows (docs/ARCHITECTURE.md,
/// "Content profiles").
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum Profile {
    /// STA64's own rules; new features start here.
    #[default]
    Native,
    /// Jan_B Engine Edits (Roots). Keeps the historical `fo4` profile key.
    Fo4,
    /// Fleet Operations 3.x (3.2.7) and its mods (Dominion War): the A2
    /// engine under the 3.x `FleetOpsHook.dll` (CON-44, D5).
    Fo3,
    /// Stock Armada II.
    Sta2Classic,
    /// Armada I.
    Sta1Classic,
    /// Fleet Operations 4, with the earlier Armada II behaviour where a
    /// rule is known to be specific to Jan_B's engine.
    FleetOps4,
}

/// Rule switches, one per behaviour row of docs/NATIVE_FEATURES.md that the
/// sim implements as a rule. The profile sets the defaults; per-ODF keys
/// switch them per unit. All off by default.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
#[non_exhaustive]
pub struct Features {
    /// Weapons, damage controls, normal weapon tech.
    pub weapon_damage_controls: bool,
    /// Point-defence cycles (numbered firing cycles).
    pub point_defense_cycles: bool,
    /// Weapons fire only inside their hardpoint's arc.
    pub fire_arcs: bool,
    /// Fore/aft/port/starboard shields instead of one pool.
    pub directional_shields: bool,
    /// Energy systems.
    pub energy_systems: bool,
    /// Turrets, linked hull turrets.
    pub turrets: bool,
    /// Team-change weapons.
    pub team_change_weapons: bool,
    /// Resources beyond dilithium (biomatter, latinum, metal).
    pub extra_resources: bool,
    /// Officer capacity per profile.
    pub officer_capacity: bool,
    /// Multi-yard builds and build queues.
    pub multi_yard_builds: bool,
    /// Construction rig: deploy, weld, reveal.
    pub construction_rigs: bool,
    /// Upgrade pods (to level 4), cocoon `EvolverClass`.
    pub upgrade_pods: bool,
    /// Hybrid research station / yard.
    pub hybrid_yards: bool,
    /// Breeders, swarm system, infestation.
    pub breeders: bool,
    /// Collective XP.
    pub collective_xp: bool,
    /// Squadrons.
    pub squadrons: bool,
    /// Station rotation.
    pub station_rotation: bool,
    /// Wreckage.
    pub wreckage: bool,
    /// Craft identity.
    pub craft_identity: bool,
    /// Cheats as sandbox commands.
    pub cheats: bool,
    /// Armada I compatibility: class labels, shields-then-death health model.
    pub a1_compat: bool,
    /// Resources are paid when a build is queued, not when it starts (Refit).
    pub pay_on_queue: bool,
    /// Point defence is a toggled special: off until switched on, it drains
    /// `specialEnergyCost` per second and switches itself off at zero energy
    /// (SIM-34; measured on stock A2 and Roots).
    pub pd_energy: bool,
    /// Point defence fires through one per-weapon timer that may go into debt
    /// (the Roots engine, SIM-34; measured). Stock point-defence lasers fire
    /// without that limit. Fleet Ops ordnance defence uses a regular cooldown.
    pub pd_debt_timer: bool,
    /// Weapons start with a random initial reload and every shot reloads
    /// `shotDelay` plus 0 to 5 % jitter; special orders are refused while
    /// reloading (SIM-35; special launchers measured, regular weapons only
    /// read from the engine's code).
    pub weapon_shot_timing: bool,
    /// No weapon fires at a unit in the first two seconds of mission time
    /// (SIM-53; measured on stock A2 and Roots + STA2 Classic).
    pub start_fire_hold: bool,
    /// The engine's crew-casualty model for a hit (SIM-39, `sta_sim::combat::casualty`;
    /// read from the executable and measured on stock A2): damage variance,
    /// `shieldProtection` bleed-through, the shield crew law (`damageThreshold`,
    /// `shieldCrewModifier`, `saneCrewLossMethod`), one location roll per hit
    /// (system hit points, crew, hull), system-death crew loss, the
    /// life-support drain and the derelict latch. Off: a hit is shields, then
    /// hull. On in every Armada II family profile (the stock routines run
    /// under `FleetOpsHook.dll` too, read from the executable, static; the
    /// profiles differ by data keys). Armada I uses the original single health
    /// pool with its own crew-loss law. Native uses the simple hit model.
    pub crew_loss_on_hit: bool,
    /// An attack approach stops `0.2 W + 5` inside weapon range, or 80 from
    /// 100 up (the Roots engine, SIM-36; read from the executable, measured).
    /// Off: `min(0.2 W + 5, 50)` (stock).
    pub attack_buffer_roots: bool,
    /// Inside `cfg_MIN_MOVE_WARP_DISTANCE` an attack approach slows to
    /// `combatSpeed` (and so leaves warp) when the target is slower (stock A2,
    /// SIM-36; read from the executable, measured). Off: only once in weapon
    /// range (Roots).
    pub attack_combat_speed: bool,
    /// A craft with an attack order fires at other enemies in range while its
    /// target cannot be hit (Roots, SIM-36; measured). Off: only at its target.
    pub attack_opportunity_fire: bool,
    /// A construction ship holds fire while it flies to a build site and
    /// builds (stock A2, SIM-36; measured). Off: it fires (Roots).
    pub builder_hold_fire: bool,
    /// A craft picks one target for all its weapons: the enemy in range with
    /// the highest `attackPower / current shields` (stock A2, SIM-36; read
    /// from the executable, measured; the Fleet Operations hooks divide by
    /// current hull plus shields, see `sta_sim::combat::targeting`). Off: each
    /// weapon takes the nearest.
    pub target_score: bool,
    /// An idle craft attacks whoever hit it or an ally in its sensor range in
    /// the last second, or joins an ally that fired (SIM-36; stock read from
    /// the executable and measured, Roots measured).
    pub idle_assist: bool,
    /// Only crafts at high movement autonomy assist (Roots, SIM-36; measured).
    pub assist_high_autonomy_only: bool,
    /// An ally that fired in the last second (not only one that was hit)
    /// draws an idle craft in (stock A2, SIM-36; read from the executable).
    /// Off: hits only (Roots).
    pub assist_on_ally_fire: bool,
    /// A shot at a moving craft can miss (SIM-73): `hitChance`, its row for
    /// the target's ODF and the to-hit modifiers decide (`sta_sim::combat::hit_roll`;
    /// read from the stock Armada II executable, static). On for stock Armada II, Fleet
    /// Operations 3 and Fleet Operations 4, whose engines run the stock routine unpatched (read
    /// from the executable and the hook, static); off in Roots, whose executable rewrites it
    /// (not implemented), and in Armada I (not compared).
    pub weapon_hit_roll: bool,
    /// A hit does the ordnance's `damageBase` row for the target's ODF when it
    /// has one (SIM-73; read from the executable, static). On for stock Armada II and the Fleet
    /// Operations family (Roots included), whose engines keep the stock row lookup (read from the
    /// executable and the hook, static); off in Armada I (not compared).
    pub weapon_target_damage: bool,
    /// A weapon fires only at what its target masks allow (SIM-73):
    /// `targetEnemyCraft`, `targetEnemyBuildings`, `targetAlliedCraft`,
    /// `targetAlliedBuildings`, `targetEnemyPlanetsOnly`, `targetLocation` and
    /// the shooter's `canAttackPlanets` / `canOnlyAttackPlanets`
    /// (`sta_sim::combat::hit_roll::can_target`; read from the stock Armada II
    /// executable, static). On for stock Armada II and the Fleet Operations family, whose
    /// engines keep the stock mask routine (read from the executable and the hook, static; the
    /// hook's extra target gate is not implemented); off in Armada I (not compared).
    pub weapon_target_masks: bool,
    /// SIM-46 (Roots): a carrier whose `weldingAnimSpeed` is 0 may be ordered
    /// to transport attack a target that still has shields; never by an AI
    /// seat. On in Fo4 (the Roots engine); off elsewhere.
    pub transport_attack_by_weld: bool,
    /// A fully cloaked craft fires only its weapons with `cloakEnable` set
    /// (SIM-73; read from the stock Armada II executable, static). Enabled in
    /// stock Armada II. Off in the Fleet Operations family, whose hook replaces the cloak test
    /// of regular fire (read from the hook, static; not implemented), and in Armada I (not
    /// compared). Other profiles use the cloak device's `disableWeapons`.
    pub weapon_cloak_fire: bool,
    /// A weapon whose `crewAffectsWeaponDelay` is on (default) reloads
    /// `weaponYellow` / `weaponRed` times slower at yellow / red crew status
    /// (SIM-74; read from the executables and hooks, static, not measured).
    /// On in every game profile; off in Native.
    pub crew_weapon_delay: bool,
    /// An empty shield pool waits `shieldDelay` after its last hit (measured on stock Armada II).
    /// On for stock Armada II and the Fleet Operations family, whose engines keep the stock
    /// shield routines (read from the executable and the hook, static), and for Armada I, whose
    /// single health pool waits the same way once it is empty (measured on the original).
    pub shield_zero_hold: bool,
    /// A beam applies its damage on the tick its life (`WeaponDef::duration`) ends, not on
    /// the tick it fires, and loses it in the cases `sta_sim::combat::weapons` lists (issue
    /// #1068; the timing is measured on stock Armada II and read from its executable,
    /// static). On for stock Armada II and the Fleet Operations family, whose engines keep the
    /// stock beam routine (read from the executable and the hook, static; FO's own `unibeam`
    /// class keeps it too, but STA64 applies the rule to the regular beam class only, not
    /// implemented yet for it); Armada I lands its beams at the end by profile; off elsewhere:
    /// a beam hits on the tick it fires.
    pub beam_damage_at_end: bool,
    /// A craft may enter or stay at warp only while its engines system has its share of hit
    /// points and the tick's speed ceiling lies above its impulse speed
    /// (`sta_sim::movement::approach`, issue #1102; read from the executable, static, not
    /// measured). On for stock Armada II and the Fleet Operations family, whose engines keep the
    /// stock routine (read from the executable and the hook, static); off elsewhere.
    pub warp_gates: bool,
    /// A craft or station whose hull reaches zero from hits stays in the world for a dying
    /// phase and is removed when it ends, by the rules `sta_sim::combat::dying` lists (issue
    /// #1100; measured on stock Armada II and read from its executable, static). On for stock
    /// Armada II, Fleet Operations 3 and 4 (the hook keeps the stock routines; read from the
    /// executable and the hook, static) and Armada I; off in Roots, whose executable changes the
    /// death timer (not implemented), and in Native: such a unit is removed on the tick its hull
    /// reaches zero.
    pub dying_phase: bool,
    /// A craft whose engines go offline coasts on its heading with decaying speed instead of
    /// stopping at once, neither turns nor moves under its own power, keeps its order and
    /// carries it out when the engines return (`sta_sim::kinematics`, issue #1031; measured
    /// on stock Armada II with engines switched off by a script). On for stock Armada II and the
    /// Fleet Operations family, whose engines keep the stock routine (read from the executable
    /// and the hook, static); off elsewhere: the craft stops where it is and loses its order.
    pub engines_off_drift: bool,
    /// The shape of a craft's way into and out of warp (`sta_sim::kinematics`, issue #1102
    /// part 2): no speed ramp. Entering, the craft holds the speed it had, is carried forward
    /// by an extra shift over the later half of a short ramp and then flies at warp speed;
    /// leaving is the mirror image. At warp it keeps steering with its normal controller and
    /// follows a new warp order without dropping out. Measured on stock Armada II. On for
    /// stock Armada II and the Fleet Operations family, whose engines keep the stock warp ramp
    /// (read from the executable and the hook, static); off elsewhere (Armada I not compared):
    /// speed ramps both ways, and a craft at warp flies straight and brakes to turn.
    pub warp_shape: bool,
    /// A torpedo of the classes in `sta_sim::combat::weapons` flies as the original's does
    /// (issue #1068): it has a life (`lifeSpan`) and vanishes without effect when it runs out,
    /// flies straight on its heading and turns toward its target at a capped rate while its
    /// `seekTime` runs, then heads for the target each tick, keeps flying straight when its
    /// target is gone. Measured and read from the executable (static) on stock Armada II. On
    /// for stock Armada II, Armada I and the Fleet Operations family, whose engines keep the
    /// stock missile routine (read from the executable and the hook, static; FO's own
    /// `unitorpedo` class runs it too and flies by it there, and in the Armada II family the
    /// engine's plain `missile` class does); off in Native: a shot homes on its
    /// target's current position every tick and has no life.
    pub ordnance_flight: bool,
    /// A craft that wants warp plans its way round the warp-suppression fields of planets
    /// (`sta_sim::nav`, issue #1148): each field, grown by the header's buffer key, costs the
    /// header's cost key in the planner (dearer, not blocked), so the craft turns before the
    /// field, goes round it and stays at warp. Measured on stock Armada II (the keys and the
    /// planner: read from the executable, static). On for stock Armada II and the Fleet
    /// Operations family, whose engines keep the stock routine (read from the executable and
    /// the hook, static); ignored on purpose in Armada I, which has no such fields; off in
    /// Native: a warp leg is planned like any move, flies into the field and drops out of warp
    /// there.
    pub warp_routing: bool,
    /// A craft under the smooth model accelerates at `backwardAccel` times its forward
    /// acceleration whenever the speed it asks for this tick is zero (`sta_sim::kinematics`):
    /// no target, arrival, turning to face a target, and the whole approach to its last point,
    /// speeding up as well as braking; an explicit `backwardAccel = 0` is no acceleration at
    /// all. Following a moving chase point keeps the forward acceleration, and the speed asked
    /// for then is the length of the component-wise product of nose and chase velocity (never
    /// negative) instead of their dot product. On for the Fleet Operations family, whose hooks
    /// patch the stock controller so (read from the hook, static); off elsewhere: stock
    /// Armada II reads `backwardAccel` and never uses it (read from the executable, static),
    /// Armada I does not read it; the loader clears the key where this is off.
    pub brake_accel: bool,
    /// A regular weapon reaches a unit whose centre lies within its range plus the shooter's and
    /// the target's bounding radii (in 3D), and an ordered special accepts a
    /// unit target as far out; the attack approach stops by the same reach (issue #883;
    /// measured on stock Armada II with parked shooters at stepped distances). Off: centre to
    /// centre, range alone.
    pub fire_reach_radii: bool,
    /// A player's special ordered at a unit or point out of reach is kept: the craft leaves warp
    /// unless the weapon has `warpEnable`, closes in and fires once in reach, then takes the
    /// order flow's follow-up (`sta_sim::orders::flow`, issue #1769; measured on stock Armada II
    /// through the order path). Off: such an order is refused, and a special that takes during
    /// warp stops the craft.
    pub special_order_approach: bool,
    /// An attack order makes a cloaked craft decloak: given to a fully cloaked craft it starts
    /// the disengage at once, and a craft that holds one disengages as soon as its engage
    /// completes (issue #1739; measured on stock Armada II). Roots' fire-from-cloak class is
    /// exempt. Off: an attack order leaves the cloak alone.
    pub attack_decloaks: bool,
}

impl Features {
    /// Every switch, in declaration order, for the content hash.
    pub(crate) fn bits(&self) -> [bool; 53] {
        [
            self.weapon_damage_controls,
            self.point_defense_cycles,
            self.fire_arcs,
            self.directional_shields,
            self.energy_systems,
            self.turrets,
            self.team_change_weapons,
            self.extra_resources,
            self.officer_capacity,
            self.multi_yard_builds,
            self.construction_rigs,
            self.upgrade_pods,
            self.hybrid_yards,
            self.breeders,
            self.collective_xp,
            self.squadrons,
            self.station_rotation,
            self.wreckage,
            self.craft_identity,
            self.cheats,
            self.a1_compat,
            self.pay_on_queue,
            self.pd_energy,
            self.pd_debt_timer,
            self.weapon_shot_timing,
            self.start_fire_hold,
            self.crew_loss_on_hit,
            self.attack_buffer_roots,
            self.attack_combat_speed,
            self.attack_opportunity_fire,
            self.builder_hold_fire,
            self.target_score,
            self.idle_assist,
            self.assist_high_autonomy_only,
            self.assist_on_ally_fire,
            self.weapon_hit_roll,
            self.weapon_target_damage,
            self.weapon_target_masks,
            self.transport_attack_by_weld,
            self.weapon_cloak_fire,
            self.crew_weapon_delay,
            self.shield_zero_hold,
            self.beam_damage_at_end,
            self.warp_gates,
            self.dying_phase,
            self.engines_off_drift,
            self.warp_shape,
            self.ordnance_flight,
            self.warp_routing,
            self.brake_accel,
            self.fire_reach_radii,
            self.special_order_approach,
            self.attack_decloaks,
        ]
    }
}
