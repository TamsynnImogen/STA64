//! The numbers and switches of the script fleets' stage machines, per game.
//!
//! Every value is a constant of the Armada II executable (stock 1.1), not a configuration key: no
//! loader writes them, so no data file overrides them (read from the executable, static; not
//! measured). Fleet Operations 3.2.7 and Fleet Operations 4 / Evolution run the stock engine's fleet
//! code unchanged, except that their hook skips a defender on its way to repair (read from the hooks,
//! static). Roots runs its own engine build, which changes the siege fleet, the attack fleet's
//! wait, the leader check of an attacking member and which orders take a ship out of its fleet
//! (read from the Roots executable, static; whether the changes are deliberate is not
//! established, they are consistent with a faster siege). Armada I has no script fleets.
//!
//! Distances are world units, times are seconds of game time.

use sta_content::Profile;

/// Which member the siege fleet's rally test looks at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RallyCheck {
    /// Every live member must be inside the rally radius.
    AllShips,
    /// Only the last member of the fleet's list (the last `AddShip`): Roots.
    LastShip,
}

/// Who attacks the defences a siege fleet breaks through.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Assault {
    /// The artillery ships, else the line ships; with neither the fleet falls back to its
    /// defence stage and gathers again.
    TypeLists,
    /// Every member except the spotter: Roots. The defence stage is never reached then.
    WholeFleet,
}

/// The ship lists a fleet keeps by each member's `shipType` letter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum List {
    /// `A`.
    Artillery,
    /// `F`.
    Frigate,
    /// `S`.
    Scout,
    /// `B`, `C`, `D` and `X`.
    Line,
    /// A repair ship (class `repairship`) of any other letter.
    Repair,
    /// Any other letter.
    Other,
}

impl List {
    pub(super) fn of(letter: Option<char>, class: &str) -> List {
        match letter {
            Some('A') => List::Artillery,
            Some('F') => List::Frigate,
            Some('S') => List::Scout,
            Some('B' | 'C' | 'D' | 'X') => List::Line,
            _ if class == "repairship" => List::Repair,
            _ => List::Other,
        }
    }
}

/// One game's fleet rules.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct FleetRules {
    /// Move fleet: a transit ends when every live member is this close to the destination.
    pub move_arrival: f64,
    /// Move fleet: a transit ends after this long in any case.
    pub move_timeout: f64,
    /// Siege fleet: the rally point lies this far from the destination, toward the first member.
    pub rally_offset: f64,
    /// Siege fleet: the rally radius.
    pub rally_radius: f64,
    /// Siege fleet: the gathering ends after this long in any case.
    pub rally_timeout: f64,
    pub rally_check: RallyCheck,
    /// Whether the fleet forms its column in place when it arrives at the rally point (it does
    /// after the time-out in every game).
    pub formup_on_arrival: bool,
    /// Added to the rally offset: half the side of the square around the rally point in which the
    /// siege fleet looks for defences.
    pub turret_buffer: f64,
    /// How often the defence list is rebuilt.
    pub recompute_defences: f64,
    /// The spotter stops this far inside its own sensor range of the target.
    pub spotting_buffer: f64,
    pub assault: Assault,
    /// The lists whose members, when hit, call the line ships to defend them, in the order they
    /// are checked (the first hit member wins).
    pub victim_lists: [List; 5],
    /// A member counts as attacked when it was hit within this window.
    pub under_attack_window: f64,
    /// The same victim calls defenders at most this often.
    pub defender_throttle: f64,
    /// Attack fleet: the wait before it moves in.
    pub attack_rally_wait: f64,
    /// Attack fleet: members farther than this from the destination count as not arrived.
    pub attack_far: f64,
    /// Attack fleet: one member must be this close.
    pub attack_close: f64,
    /// Attack fleet: the share of the fleet that may stay out of `attack_far`, exclusive.
    pub attack_failure_rate: f64,
    /// Attack fleet: the attack ends after this long without damage to any member...
    pub attack_quiet: f64,
    /// ...and at least this long in the stage.
    pub attack_min_time: f64,
    /// A member on an attack order checks it against its leader's only below this movement
    /// autonomy (0 low, 1 medium, 2 high): two failed checks in a row and it leaves the fleet.
    pub sync_below_autonomy: u8,
    /// Roots: build, mine and colonize orders and one into a wormhole take any member out of its fleet, and repair,
    /// search-and-destroy and scout orders a member whose team is not run by the computer.
    pub leave_on_work_orders: bool,
    /// The Fleet Operations hook: a line ship on its way to a yard for repair is not sent to
    /// defend (stock skips only a ship repairing another).
    pub defender_skips_repair_trip: bool,
    /// Defend fleet: rally radius and time-out.
    pub defend_rally_radius: f64,
    pub defend_rally_timeout: f64,
    /// Defend fleet: half the side of the square around the destination holding the stations it
    /// guards, and the reach of its random repositioning.
    pub defend_area: f64,
    /// Defend fleet: how often the station list is rebuilt.
    pub defend_recompute: f64,
    /// Defend fleet: it repositions after this long in place without being attacked...
    pub defend_wait: f64,
    /// ...within this window.
    pub defend_under_attack: f64,
}

/// The stock Armada II values, also those of both Fleet Operations engines.
const STOCK: FleetRules = FleetRules {
    move_arrival: 800.0,
    move_timeout: 60.0,
    rally_offset: 1400.0,
    rally_radius: 1000.0,
    rally_timeout: 60.0,
    rally_check: RallyCheck::AllShips,
    formup_on_arrival: true,
    turret_buffer: 400.0,
    recompute_defences: 30.0,
    spotting_buffer: 50.0,
    assault: Assault::TypeLists,
    victim_lists: [List::Artillery, List::Frigate, List::Other, List::Line, List::Scout],
    under_attack_window: 3.0,
    defender_throttle: 5.0,
    attack_rally_wait: 4.0,
    attack_far: 700.0,
    attack_close: 300.0,
    attack_failure_rate: 0.25,
    attack_quiet: 20.0,
    attack_min_time: 7.0,
    sync_below_autonomy: 2,
    leave_on_work_orders: false,
    defender_skips_repair_trip: false,
    defend_rally_radius: 1000.0,
    defend_rally_timeout: 15.0,
    defend_area: 750.0,
    defend_recompute: 10.0,
    defend_wait: 20.0,
    defend_under_attack: 6.0,
};

impl FleetRules {
    pub(super) fn for_profile(profile: Profile) -> FleetRules {
        match profile {
            // Roots: the rally tests only the last member, with a smaller radius and a much
            // shorter time-out, and forms the column only after the time-out; every member
            // assaults; the defence list is rebuilt nearly all the time; the attack window is
            // longer, and a hit scout no longer calls defenders (the fifth list repeats the
            // fourth); the attack fleet moves in at once.
            Profile::Fo4 => FleetRules {
                rally_radius: 800.0,
                rally_timeout: 15.0,
                rally_check: RallyCheck::LastShip,
                formup_on_arrival: false,
                recompute_defences: 2.0,
                assault: Assault::WholeFleet,
                victim_lists: [List::Artillery, List::Frigate, List::Other, List::Line, List::Line],
                under_attack_window: 10.0,
                attack_rally_wait: 0.0,
                // Its order intake also drops ships on work orders; a member attacking checks its
                // leader only at low autonomy; the hook's defender skip.
                sync_below_autonomy: 1,
                leave_on_work_orders: true,
                defender_skips_repair_trip: true,
                ..STOCK
            },
            // Fleet Operations 3.2.7 and 4: the stock engine's fleets plus the hook's defender skip.
            Profile::Fo3 | Profile::FleetOps4 => FleetRules { defender_skips_repair_trip: true, ..STOCK },
            // STA64's own profile takes the stock rules; Armada I has no fleets.
            Profile::Native | Profile::Sta2Classic | Profile::Sta1Classic => STOCK,
        }
    }
}

/// Seconds of game time as ticks, rounded to the nearest tick.
pub(super) fn ticks(seconds: f64) -> u64 {
    (seconds * f64::from(sta_core::TICK_HZ)).round() as u64
}
