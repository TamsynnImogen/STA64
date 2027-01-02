// These fixtures have no active rows in any snapshot section added after format 59.
pub const AFTER_FORMAT_59: &[u8] = &[
    2, 0,       // 61: movement groups
    0,          // 62: weapon research cutoff
    1, 0,       // 63: alert fire targets
    1, 0, 0, 0, // 64: wormhole links
    0,          // 65: idle seats
    1, 0,       // 66: region state
    1, 0, 0, 0, // 69: wormhole transit
    1, 0,       // 71: latinum tally
    1, 0, 0,    // 72: asteroid belts
    0, 0, 0, 0, 0, // 73: dock motions and command policy
    0, 0, 0,    // 74: script pause
    0, 0,       // 75: cannon progress and colony beams
    0,          // 76: rank progress
    0, 0, 0,    // 77: Fleet Operations actors and cannon history
    0, 0, 0,    // 78: Fleet Operations match state
    0, 0,       // 79: ammunition and resupply weapons
    0,          // 80: deleting wormholes
    0,          // 81: expiring wormholes
    0,          // 82: craft stored inside wormholes
    0, 0,       // 83: colony pod flights and landing craft
    1, 1, 100,  // 84: Ferengi policy
    0,          // 85: Collect Latinum match rules
    0,          // 86: Capture the Flag state
    0,          // 87: Colonize Planets state
    0,          // 88: Defend Planet state
    0,          // 89: Assault deadline and results
    0, 0, 0,    // 90: cargo trade display, trade totals and disabled map lights
    0,          // 92: automatic special weapon teams
    0,          // 93: Armada I fractional damage
    0,          // 94: black-hole drift velocities
    0,          // 95: stock mine flight state
    0,          // 99: stock torpedo vertical headings
    0,          // 101: Armada I team dilithium maxima
    0,          // 103: Armada I attack paths in progress
    0,          // 104: Armada I beam aim records
    0,          // 107: Armada I allied victory
    0,          // 110: Armada I hero flags
    0, 0,       // 112: Armada I exploration and legacy scout flag
    0,          // 113: Armada I flight state
    0,          // 114: Armada I scripted special attacks
    0,          // 115: station rotations
    0,          // 116: mounted turret traverse
    0,          // 119: Armada II engine Borg flight state
    0,          // 120: other resource pools of nodes
    0,          // 121: craft names
    0, 0,       // 122: Fleet Operations cloak requests and recloak timers
    0, 0,       // 123: hit locations of shots and beams in flight
    0,          // 125: aim nodes of shots in flight
    0,          // 126: smooth control pitch and bank
    0,          // 127: mine arrays
];
/// The empty sections the development format appends after format 127.
pub const DEV_APPENDED: &[u8] = &[
    0, // special energy maximums missions wrote
    0, // resource node flags missions wrote
    0, 0, 0, // wormhole names, holding beam counts and nebula switches missions wrote
    0, // crew trade tally
    0, // craft-system fields missions wrote
    0, // resource nodes each seat has seen
    0, 0, // draw scales and seat colours missions wrote
    0, // freighters' remembered drop-off stations
    0, // computer players' resource plans
    0, // the game-speed setting a mission script set (none)
    0, // per-object invincible flags missions wrote
    0, // converted Mine attacks
    0, // guided freight motions
    0, // `HardpointShift` mounts' last nodes
    100, // the build-time modifier (the default, in percent)
    0, // freighters' mining shots
    0, // the campaign difficulty factor on mining
    0, // the invalid-target marks
    0, // the live probe torpedoes
    0, // the units hostile to every other class
    0, // the crafts whose last commanded special was beneficial
    0, // the kept orders to use a replacement weapon
    0, // the replacement results warping in
    1, // the match's map depth (the normal one)
    0, // the computer players' build-time handicaps
    0, // the computer players' cost handicaps
    0, // the match's unit cost modifier (none)
    0, // the gates' last emptied queues
    0, // the computer players' scouting plans
    0, // the computer seats whose plan skips the replacement tech test
    0, // the fly-by runs
    0, // the `warpIn` weapons' last points
    0, // the scripted-mission mark (false)
    0, 0, // the unowned scavengers' homes and pursuits
    0, // the AI-team flags mission scripts wrote
    0, // the unowned scavengers on their way home with a tow
    0, // the computer players' base sites
    0, // the teams' peak threats
    0, // the seats out once the match is decided
    0, // the flights of Roots' artillery rounds
    0, // the craft whose weapons went down (`overrideSubSystem`)
    0, 0, // the orders `replacementMaintainOrders` hands on and the ends of queued moves
    0, // the open spots damaged craft without a yard fly to
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, // what the next tick takes up (fifteen empty lists)
    0, // the teams of effect objects that are gone
    0, // the running shield charges
    0, // the points of group moves' files on each craft's way
    0, // the craft flying over stations
    0, // the computer seats' levels
    0, // the escorts through a gate before their ward or carrier
    0, 0, 0, // the match options that are not at their default
    0, 0, // the death shockwaves and the units' last attackers
    0, 0, 0, // what scripts read of builds and trade visits that are over
    0, // the race each planet last lived under
    0, // the campaign level's factors on damage
    0, // the banks of cannons that bank shots
    0, // the bio pulses under way
    0, 0, 0, 0, 0, // script-written fields, goods keys and kept rally points
    0, // the repulsion waves under way
];
pub const FROM_EMPTY_MOVE_MODE_TO_FORMAT_59: &[u8] = &[1, 0, 1, 0, 1, 0, 1, 0, 1, 1, 0];

/// The fixture through format 59, before the first groups record (and without the development
/// format's appended sections and build fingerprint trailer).
pub fn before_groups(bytes: &[u8]) -> &[u8] {
    let records = if bytes[4..6] == sta_sim::snapshot::DEV_FORMAT.to_le_bytes() {
        bytes[..bytes.len() - sta_sim::fingerprint::LEN].strip_suffix(DEV_APPENDED).expect("empty development sections")
    } else {
        bytes
    };
    records.strip_suffix(AFTER_FORMAT_59).expect("empty sections after format 59")
}

/// The part of an empty-tail fixture before its format 52 move-mode record.
pub fn before_move_mode(bytes: &[u8]) -> &[u8] {
    before_groups(bytes)
        .strip_suffix(FROM_EMPTY_MOVE_MODE_TO_FORMAT_59).expect("empty move-mode section")
}
