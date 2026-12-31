//! What a campaign seat starts with (the map's team table).
//!
//! A mission's game is built bare (`Sim::from_setup`): no seat has stock, crew or an officer limit,
//! because those come from a race loadout that only a skirmish start places. The original takes a
//! mission's start values from the map itself (`RTS_CFG.h`: its `STARTING_*` values are "ignored by
//! single player - they get loaded from the map itself"), from the team table
//! [`sta_bzn::team_starts`] reads. This module turns that table into ordinary script-privileged
//! edits that the mission runtime sends before the script's first step
//! (queued while the runtime is built, so they are the script's first commands, ahead of anything it
//! queues while it loads: a `Set*` at load time wins, an `Add*` adds to the start value); `Map`, the snapshot and the replay layout
//! do not change, and a replay carries the edits as the commands they are.
//!
//! Rule STA64 follows: seat `n` (Armada team `n + 1`) gets its block's dilithium, latinum, metal and
//! biomatter ("supply" in Fleet Operations) as `Edit::Cargo` (resource ids 0 to 3), its crew as
//! `Edit::TeamCrew` (an Armada I crew maximum first, as a raw capacity edit) and its officer limit as
//! `Edit::MaxOfficers`, only while the seat has no crew pool and
//! no officer limit yet (a host that placed a loadout is left alone), crew and officer limit only when
//! the table gives more than 0 (except an Armada I crew, below). The table is read in both block shapes (see [`sta_bzn::team_table`]); its values are the start
//! values, not an addition to the header's `STARTING_*` defaults. Evidence: read from data for every map;
//! measured for `a2_fed01` (the table's first block equals the stock game's start bar: dilithium,
//! latinum, metal, crew); the officer limit is read from data only. The biomatter slot: read from the
//! Fleet Operations executable, static (the team loader stores it into the biomatter field after the
//! pre-load defaults, for newer file versions); the header's `STARTING_BIOMATTER` is not read by that
//! executable; for Armada II maps the same slot is applied by inference (its executable was not read).
//!
//! Team colour: every seat whose team record names a palette entry gets that entry of the content's team
//! colour table ([`sta_content::TeamPalette`]) as `Edit::SeatColour`, the state a script's `player.color`
//! write sets, whether or not a host placed a loadout. Rule: the original applies the lobby's colours only
//! outside its scripted-mission game type; in a mission every team keeps the colour its map record names,
//! the entry of the colour table, and that is what `player.color` reads before a script writes one (read from
//! the executable and the Roots loader, static). A number past the table, or a name the file does not set,
//! writes nothing (the seat keeps its palette colour; not read). An Armada I table carries no colour here: the
//! client applies an Armada I map's own team colours itself.
//!
//! An Armada I map's own team table gives dilithium, crew and officer limit ([`from_a1_table`]); the install
//! header's `cfgStartingDilithium`, `cfgStartingCrew` and `cfgMaxOfficers`, for the Armada II family its
//! `STARTING_*` stocks, apply only to a map without a table ([`StartStock::or_header`]). "A host placed a loadout" asks for a written crew pool or a written
//! officer limit, never the derived limit: Armada I content derives one for every seat.
//!
//! Order: the map's values first, then the script's own writes (it runs after them, so its `Set*`
//! wins and its `Add*` adds). Grade: that a map's values are in place before the script's init is not
//! measured in the original and not read from its executable; it is STA64's rule, chosen because the
//! original script calls (read from data) all set or add to a team's stock and none assumes it is empty.
//!
//! A table value of 0 for crew (Armada II family) or the officer limit is not written (grade: not measured;
//! what a literal 0 means there is not established): the seat keeps no crew pool or no officer limit, and in
//! the sim an unwritten officer limit means no limit, so a seat whose table says 0 is not held back by officers.
//! An Armada I crew of 0 is written (see [`from_a1_table`]).

use sta_core::{Fixed, PlayerId};
use sta_sim::command::{CommandKind, Edit, TeamOp};
use sta_sim::view::WorldView;
use sta_vfs::Vfs;

use crate::api::Ctx;

/// One seat's start values, whole units.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeatStart {
    pub seat: PlayerId,
    /// `None`: not written (a header start carries dilithium only).
    pub dilithium: Option<i32>,
    /// Maximum dilithium supplied by an Armada I team record.
    pub max_dilithium: Option<Fixed>,
    pub latinum: Option<i32>,
    pub metal: Option<i32>,
    /// Biomatter (supply).
    pub biomatter: Option<i32>,
    /// `None` when the table gives 0 (an Armada I table's 0 is written: an empty
    /// stock the starbases fill).
    pub crew: Option<i32>,
    /// The seat's own crew capacity (an Armada I table); `None` keeps the rules'.
    pub crew_capacity: Option<i32>,
    /// `None` when the table gives 0.
    pub officers: Option<i32>,
    /// `officers` is the cap shown at the start, including the officer gain of the stations the seat owns
    /// finished at the start (an Armada I map record): [`queue`] writes it minus those gains as the base.
    pub officers_include_stations: bool,
    /// The team record's palette entry number (`sta_bzn::TeamStart::colour`): the seat's team colour in a
    /// mission. `None` for an Armada I table and the header start.
    pub colour: Option<u32>,
}

const LIMIT: f32 = 1_000_000_000.0;

fn whole(v: f32) -> i32 {
    if v.is_nan() { 0 } else { v.clamp(0.0, LIMIT) as i32 }
}

/// The start values of the map `bzn` (`a2_fed01.bzn`) of `vfs`, one per seat in the table; empty when
/// the map carries no table or is not there. A map that is there and cannot be read is refused: see
/// [`from_read`].
pub fn read_start_stock(vfs: &Vfs, bzn: &str) -> StartStock {
    from_read(bzn, vfs.read(&format!("bzn/{bzn}")))
}

/// [`read_start_stock`] of what reading the map gave. A map without a team table is not the same as a
/// map that could not be read: the first takes the install header's start ([`StartStock::or_header`]),
/// the second is refused, so nothing is granted and the runtime lists it once as an unsupported use.
/// Granting the header's values there would give the seats a start the map may not say. A map that is
/// not in the file system at all (`None`) is treated as before, like a map without a table: a host may
/// run a mission on a map it built itself.
pub fn from_read(bzn: &str, read: Option<std::io::Result<Vec<u8>>>) -> StartStock {
    let bytes = match read {
        Some(Ok(bytes)) => bytes,
        Some(Err(e)) => return StartStock { seats: Vec::new(), refused: Some(format!("map {bzn} could not be read ({}): no start values", e.kind())) },
        None => return StartStock::default(),
    };
    match sta_bzn::team_table(&bytes) {
        sta_bzn::TeamTable::Found(t) => StartStock { seats: from_table(&t), refused: None },
        sta_bzn::TeamTable::Refused(runs) => StartStock { seats: Vec::new(), refused: Some(format!("map team table refused (block runs {runs:?}): no start values")) },
        sta_bzn::TeamTable::Absent => match sta_bzn::a1::team_table(&bytes) {
            sta_bzn::a1::A1StartTable::Found(t) => StartStock { seats: from_a1_table(&t), refused: None },
            sta_bzn::a1::A1StartTable::Refused => StartStock { seats: Vec::new(), refused: Some("map team table refused (Armada I team block is not the expected shape): no start values".into()) },
            sta_bzn::a1::A1StartTable::Absent => StartStock::default(),
        },
    }
}

/// [`SeatStart`]s of an Armada I map's team table ([`sta_bzn::a1::team_starts`]): team `n + 1` for seat `n`,
/// dilithium, its maximum, crew, crew maximum and officer limit (the other stocks are not in that table). A crew
/// of 0 is written (the team's crew is a number from the start, and starbases add to it; read from the
/// executable, static, and measured); a maximum or officer limit of 0 is not.
///
/// Evidence: read from data. Field meaning (dilithium, officer limit): inferred from data agreement
/// and one player report (see [`sta_bzn::a1::team_starts`]), interim; crew and crew maximum are read from
/// the executable, static, and measured. Seat `n` = team `n + 1` rests on the
/// colour table's team order and the converted-mission numbering: not measured.
///
/// Interim rule, officer limit: the record is the cap shown at the start. [`queue`] writes the base as the
/// record minus the officer gains of the gain-giving stations the seat owns finished at the start (the sim's
/// own derived gains, read from the view), so the cap at the start equals the record; a station finished
/// later adds its gain on top and a lost station takes it away, as the sim derives for any Armada I seat. A
/// base that would be negative (the stations' gains exceed the record) is clamped at 0, so the cap is then
/// the gains alone. The subtraction assumes a race officer multiplier of 1. Grade: read from data, the
/// reading inferred; not measured in the running original; a player's observation at the start is the only
/// run-time evidence. Interim.
// TODO: measure in the original whether a mission's cap at the start is the record or the record plus the starting stations' gains.
pub fn from_a1_table(table: &[sta_bzn::a1::A1TeamStart]) -> Vec<SeatStart> {
    table
        .iter()
        .enumerate()
        .map(|(n, t)| SeatStart {
            seat: PlayerId(n as u8),
            dilithium: Some(whole(t.dilithium)),
            max_dilithium: (t.max_dilithium.is_finite() && t.max_dilithium >= 0.0)
                .then(|| Fixed::from_f64(f64::from(t.max_dilithium.min(LIMIT)))),
            latinum: None,
            metal: None,
            biomatter: None,
            crew: Some(whole(t.crew)),
            crew_capacity: Some(whole(t.max_crew)).filter(|&c| c > 0),
            officers: Some(t.officers.clamp(0, LIMIT as i32)).filter(|&o| o > 0),
            officers_include_stations: true,
            colour: None,
        })
        .collect()
}

/// What a host read from a mission's map: the seats' start values, or why none were taken.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StartStock {
    pub seats: Vec<SeatStart>,
    /// The map holds table-shaped records that are not exactly one table of eight blocks, or the map
    /// could not be read at all: nothing was granted, and the runtime lists this once as an unsupported use.
    pub refused: Option<String>,
}

/// [`SeatStart`]s of a team table, block `n` for seat `n`.
pub fn from_table(table: &[sta_bzn::TeamStart]) -> Vec<SeatStart> {
    table
        .iter()
        .enumerate()
        .map(|(n, t)| SeatStart {
            seat: PlayerId(n as u8),
            dilithium: Some(whole(t.dilithium)),
            max_dilithium: None,
            latinum: Some(whole(t.latinum)),
            metal: Some(whole(t.metal)),
            biomatter: Some(whole(t.biomatter)),
            crew: Some(whole(t.crew)).filter(|&c| c > 0),
            crew_capacity: None,
            officers: Some(t.officers.clamp(0, LIMIT as i32)).filter(|&o| o > 0),
            officers_include_stations: false,
            colour: t.colour,
        })
        .collect()
}

/// The start values of an install whose `RTS_CFG.h` carries one start for every team, for each of `seats`:
/// what a map without a team table gives its seats. The Armada II family writes `STARTING_*`
/// ([`family_start`]), Armada I `cfgStartingDilithium`, `cfgStartingCrew` and `cfgMaxOfficers`, of which
/// each absent key leaves its field unset. Empty when the header has none of the keys.
pub fn header_start(rules: &sta_content::Rules, seats: impl IntoIterator<Item = PlayerId>) -> Vec<SeatStart> {
    if rules.mission_start().is_set() {
        return seats.into_iter().map(|seat| family_start(rules.mission_start(), seat)).collect();
    }
    let h = rules.legacy_start();
    let whole = |v: Option<i64>| v.map(|v| v.clamp(0, i64::from(LIMIT as i32)) as i32).filter(|&v| v > 0);
    let (dilithium, crew, officers) = (h.dilithium.map(|v| v.clamp(0, i64::from(LIMIT as i32)) as i32), whole(h.crew), whole(h.officers));
    if dilithium.is_none() && crew.is_none() && officers.is_none() {
        return Vec::new();
    }
    seats.into_iter().map(|seat| SeatStart { seat, dilithium, max_dilithium: None, latinum: None, metal: None, biomatter: None, crew, crew_capacity: None, officers, officers_include_stations: false, colour: None }).collect()
}

/// The Armada II family's start of a team without a team table: the four `STARTING_*` stocks, an absent
/// one as zero, their sum as biomatter (`STARTING_BIOMATTER` is not read), and the officer limit
/// `SINGLE_PLAYER_OFFICER_LIMIT` (at most `MAX_OFFICERS`). As in [`from_table`] crew and officer limit are written only above 0.
/// Read from the Armada II executable, static; Fleet Operations and Roots keep the routine.
fn family_start(h: sta_content::MissionStart, seat: PlayerId) -> SeatStart {
    let [dilithium, latinum, metal, crew] = [h.dilithium, h.latinum, h.metal, h.crew].map(|v| v.unwrap_or(0).max(0));
    let whole = |v: i64| v.min(i64::from(LIMIT as i32)) as i32;
    SeatStart {
        seat,
        dilithium: Some(whole(dilithium)),
        max_dilithium: None,
        latinum: Some(whole(latinum)),
        metal: Some(whole(metal)),
        biomatter: Some(whole(dilithium + latinum + metal + crew)),
        crew: Some(whole(crew)).filter(|&c| c > 0),
        crew_capacity: None,
        officers: h.officers.map(whole).filter(|&o| o > 0),
        officers_include_stations: false,
        colour: None,
    }
}

impl StartStock {
    /// The map gave no team table (and none was refused): the install header's start for `seats`.
    pub fn or_header(mut self, rules: &sta_content::Rules, seats: impl IntoIterator<Item = PlayerId>) -> StartStock {
        if self.seats.is_empty() && self.refused.is_none() {
            self.seats = header_start(rules, seats);
        }
        self
    }
}

impl SeatStart {
    /// The edits this seat needs: cargo first, then crew and officer limit (the sim takes both for any
    /// seat of the game, in command order). A seat that already has crew or an officer limit came from
    /// a placed loadout (a skirmish start) and takes nothing: whether it holds stock is not asked,
    /// because passive income can open a stock slot on the tick before a host's first think.
    pub(crate) fn edits(&self, has_loadout: bool) -> Vec<Edit> {
        if has_loadout {
            return Vec::new();
        }
        let mut out = Vec::new();
        if let Some(cap) = self.max_dilithium {
            out.push(Edit::TeamPool(self.seat, TeamOp::DilithiumCapacityA1, cap));
        }
        // Resource ids: 0 dilithium, 1 latinum, 2 metal, 3 biomatter.
        for (res, v) in [(0u8, self.dilithium), (1, self.latinum), (2, self.metal), (3, self.biomatter)] {
            if let Some(v) = v {
                out.push(Edit::Cargo(self.seat, res, Fixed::from_int(v)));
            }
        }
        // Before the stock, so that nothing is clamped to the rules' capacity.
        if let Some(c) = self.crew_capacity {
            out.push(Edit::TeamPool(self.seat, TeamOp::CapacityRaw, Fixed::from_int(c)));
        }
        if let Some(c) = self.crew {
            out.push(Edit::TeamCrew(self.seat, Fixed::from_int(c)));
        }
        if let Some(o) = self.officers {
            out.push(Edit::MaxOfficers(self.seat, Fixed::from_int(o)));
        }
        out
    }
}

/// Queue the start values of `seats` as script edits and show them in the ctx's view: called once, while
/// the runtime is built, before the script loads.
pub(crate) fn queue(ctx: &mut Ctx, start: StartStock) {
    if let Some(why) = &start.refused {
        ctx.unsupported(why);
    }
    let mut shown = Vec::new();
    for mut seat in start.seats {
        let Some(p) = ctx.view.players.iter().find(|p| p.id == seat.seat) else { continue };
        let placed = placed_loadout(&ctx.view, p);
        if !ctx.content.as_deref().is_some_and(|db| db.profile() == sta_content::Profile::Sta1Classic) {
            seat.max_dilithium = None;
        }
        if seat.officers_include_stations && !placed {
            seat.officers = seat.officers.map(|record| record.saturating_sub(starting_gains(ctx.content.as_deref(), p)).max(0));
        }
        shown.extend(seat.edits(placed));
        // A mission seat is drawn in its map colour whatever placed it (see the module).
        if let Some(rgb) = seat.colour.and_then(|i| ctx.content.as_deref()?.team_palette().entry(i)) {
            shown.push(Edit::SeatColour(seat.seat, rgb));
        }
    }
    show(&mut ctx.view, &shown);
    for e in &shown {
        let _ = ctx.try_push(PlayerId::SCRIPT, CommandKind::Edit(e.clone()));
    }
    ctx.start_view = shown;
}

/// Whether a host placed a loadout for `p`: a written crew pool or a written officer limit. The derived
/// limit (`PlayerView::officers`, `SeatView::officer_limit`) is not asked: Armada I content derives one for
/// every seat, written or not, so it cannot tell a placed loadout from a bare mission seat.
fn placed_loadout(view: &WorldView, p: &sta_sim::view::PlayerView) -> bool {
    p.crew.is_some() || view.attrs.seats.iter().any(|s| s.player == p.id && s.officer_base.is_some())
}

/// The officer gains in `p`'s derived cap while no base is written: the derived cap (Armada I content) less
/// the header base the sim starts from. 0 for content without the Armada I officer rules.
fn starting_gains(content: Option<&sta_content::ContentDb>, p: &sta_sim::view::PlayerView) -> i32 {
    let Some(db) = content.filter(|db| db.a1_officers()) else { return 0 };
    let baseline = db.a1_starting_officers().unwrap_or(0);
    let derived = p.officers[1].to_bits() >> 32;
    i32::try_from(derived).unwrap_or(i32::MAX).saturating_sub(baseline).max(0)
}

/// What the sim will hold once `edits` are applied, in `view`: the script's first step reads it.
pub(crate) fn show(view: &mut WorldView, edits: &[Edit]) {
    for e in edits {
        if let Edit::TeamPool(player, TeamOp::DilithiumCapacityA1, cap) = *e {
            match view.attrs.seats.binary_search_by_key(&player, |seat| seat.player) {
                Ok(i) => view.attrs.seats[i].dilithium_cap = Some(cap),
                Err(i) => view.attrs.seats.insert(i, sta_sim::attrs::SeatView {
                    player, dilithium_cap: Some(cap), ..Default::default()
                }),
            }
            continue;
        }
        if let Edit::SeatColour(seat, rgb) = *e {
            let rows = &mut view.appearance.seat_colours;
            match rows.binary_search_by_key(&seat, |row| row.0) {
                Ok(i) => rows[i].1 = rgb,
                Err(i) => rows.insert(i, (seat, rgb)),
            }
            continue;
        }
        let seat = match e {
            Edit::Cargo(p, ..) | Edit::TeamCrew(p, _) | Edit::MaxOfficers(p, _) => *p,
            _ => continue,
        };
        let Some(pv) = view.players.iter_mut().find(|p| p.id == seat) else { continue };
        match e {
            Edit::Cargo(_, res, v) => {
                pv.resources.resize(pv.resources.len().max(4), Fixed::ZERO);
                pv.resources[usize::from(*res)] = *v;
            }
            Edit::TeamCrew(_, v) => pv.crew = Some(*v),
            Edit::MaxOfficers(_, v) => pv.officers[1] = *v,
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests;
