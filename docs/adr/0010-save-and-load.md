# ADR 0010: Save and load

- **Status:** proposed; approved by Cedric 2026-12-24; accepted once Tammy
  approves the pull request that records this (#2563)
- **Date:** 2026-11-27, brought up to date and extended to mission saves
  2026-12-15 (V8 to V10, the amendments under V4 and V5).
- **Deciders:** the project lead and the repository owner.
  The file was merged as proposed in #1275 and its decisions recorded in #1314.
  The recommendations of #1275 were accepted by the project lead on
  2026-11-27, the open points on 2026-12-15 and the ADR as a whole on
  2026-12-24; the repository owner's decision is pending. Accepted when both
  have approved, the repository owner by approving #2563 (the 2026-12-15 pull
  request was merged with the ADR still proposed); not binding before. V9 touches
  mission Lua (ADR 0004 D13), so both approve it in any case.
- **Relates to:** issue #1032; [ADR 0002](0002-deterministic-simulation.md); [ADR 0003](0003-clean-room-content-policy.md); [ADR 0004](0004-modding-v1.md) D10, D13; [ADR 0005](0005-network-after-net-01.md) N2, N5; [ADR 0012](0012-vendored-patched-lua.md); WORKPLAN SIM-10, SIM-11, SIM-61, SIM-81, SIM-83, UI-20, UI-55, UI-56, AI-07, LUA-15, LUA-43, LUA-44, LUA-45, CON-40, CON-57

## Context

Players ask for Save game and Load game in the in-game menu (#1032). A save
is a file players keep on disk and pass around, so what it promises, what it
contains and how it restores a mission are hard to change once saves exist.

What STA64 had when this was first written (2026-11-27): the sim snapshot
(SIM-10), which holds the whole simulation; the replay (SIM-11), which holds
the setup, every command and digests and is checked by re-running the sim;
network resync, which loads a host snapshot and the turns after it.
Controllers (the skirmish AI, the mission AI hub and the mission's Lua
script) run on the host only and are in neither: replays record their
commands and never run them again (WORKPLAN assumption D3).

What STA64 has now (2026-12-15), built on this ADR while it was proposed:

- **The container** (SIM-81, #1320): the save file of V2 and V3, with the
  refusals of V1. Its version is 10 as of 2026-12-24 (2 in #1402: the warp option; 3 in #1655:
  mission saves; 4 in #1970: the tech level; 5 in #2016: the sim fingerprint
  of V1's amendment; 6 to 10: further match options in the header).
- **The client's save and load path** (UI-55, #1322) and **the Save and Load
  screens** (UI-56, #1344; per-game layouts in #1901, #1920 and #1931), with
  V7's reasons for refusing a save.
- **Round-trip tests** (#1307) and later save repairs and coverage: research
  pod races (#1664), an Armada I save repair (#1669), capped skirmish waves
  (#1670), journals kept across repeat construction (#1893) and named spawns
  (#1912), saves exercised in #1924 and #1999.
- **Skirmish AI state as data** (V5; `sta_ai` `skirmish/save.rs`, #1654).
- **Mission saves by re-run** (V4; #1654 and #1655): the client's answers to
  a script (movie, message, sound, cineractive and Enter replies, text input)
  are commands in the journal; the mission's controller record is a trace of
  what the script and its AI seats issued on each tick (commands and AI
  requests); a load rebuilds the game from tick 0 with the script attached,
  off the render thread and cancellable, checks every tick's digest and every
  controller output against the save, and refuses on any difference.
- **Reproducible mission Lua** (#1303; ADR 0012, proposed): the same script
  with the same inputs does the same thing in every Lua state and process.

What a save needs beyond the snapshot:

- **Game identity:** map, mod chain, seats, options, seed, local seat. In the
  replay header and the capture index; not in the snapshot.
- **AI state:** plain Rust data (queues, waves, its own generator, the mission
  plans and switches). Serialisable with work.
- **Client state:** explored fog, camera, control groups. Small and plain.
- **Mission script state:** the Lua VM (globals, upvalues, class instances,
  coroutines), callbacks held as Lua function handles, and the runtime's own
  records (objectives, timers, monitors, cineractive state, the script's
  random stream). Nothing of it can be serialised today, and Lua has no
  state persistence of its own. This is the hard part.
- **Identity the content digest does not cover:** the map file, the mission
  script and its includes, the AI plans, the converter version of a converted
  script.

The formats move fast: the snapshot format went from 1 to 51 in its first
19 days (49 commits changed the number), the network protocol number changed
in 22 commits and the replay format in 7. The one migration
that exists (snapshot 50 read by 51) needed its own content-hash variant.
Since 2026-12-14 the snapshot and replay numbers are frozen until the
beta and a build fingerprint refuses other builds' files instead (V1's
amendment).

The original games save single-player games from the in-game menu and load
them from there and from the single-player menu (stated in the Armada II
manual); their missions save their own variables through save callbacks
(read from the executable, static). In more detail (static, 2026-12-15):

- **Armada I and Armada II mission DLLs** register one save and one load
  function with the engine when they start. The save function writes each of
  the mission's variables (its engine-side counters and timers and its plain
  values such as unit handles) one by one with its name; the load function
  reads the same list back in the same order. On a loaded game the engine
  loads the DLL again without running its start entry. The engine saves the
  world itself. (Read from the mission DLLs and the Armada I engine's export
  table, static.)
- **The Fleet Operations and Roots Lua loader** keeps nothing of the script
  across a load: it starts a new Lua state, runs the script again from the
  top and calls the script's resume method instead of its start method. A
  script that wants data back writes it with the loader's save calls (strings,
  numbers as 4-byte floats, booleans, into a fixed-size buffer) and commits
  it; the loader stores the committed bytes in the names of hidden placeholder
  craft on the map, so the engine's ordinary save carries them, and the
  script's load call reads them back from those craft. (Read from the
  loader's published source and the Roots loader DLL, static.) The stock
  Roots missions neither commit data nor define the resume method (read from
  data), so in the original a loaded Roots mission starts its script state
  over on the saved world.

## Decision

**Scope: skirmish saves first.** The first saves are single-player skirmish
saves (Instant Action against computer players), saved and loaded by hand;
mission saves follow once V4's conditions hold (see "Not in v1"). The
container, the controller state and the client's load path are built for the
skirmish and reused by missions.
*Accepted by the project lead on 2026-11-27; the repository owner's decision
is pending.*
*Status 2026-12-15:* skirmish saves shipped first (#1320, #1322, #1344);
single-player mission saves followed in #1654 and #1655, by V4. V8 to V10
state the rules mission saves keep to.

**V1. Saves are valid only for the formats and content they were made with.**
A save loads in a build that reads its container version, its snapshot format
and seam revision, with a content database of the same hash, the same map
file and, for a mission, the same script identity. Anything else is refused
before loading, with a message that names the first mismatch (older STA64,
other content, map changed, script changed, damaged file). No migration code
is written for any format. During development most updates will therefore
make older saves unloadable; the load list says so instead of failing.
*Rejected:* migration per format (one reader and fixture per bump, at the
current rate several a week, for a feature that is not the product);
loading on a content mismatch (D10; the sim reads content by index).
Revisited by a later ADR when the formats are declared stable.
*No migration, refusal with the reason: accepted by the project lead on
2026-11-27; the repository owner's decision is pending.*
*Amended 2026-12-14 (frozen formats; approved by Cedric, pending Tammy's
review) and 2026-12-24 (Cedric, #2563: the freeze lasts until the beta, not
until the first alpha; until then saves and replays need not load in another
version):* until the beta the snapshot and replay format
numbers no longer move per change (parallel pull requests formed rebase
chains over them). A save, snapshot or replay made by a development build
instead carries that build's sim fingerprint, a digest of the simulation
crates' sources without their test code (`sta_sim::SIM_FINGERPRINT`), and a
build with another fingerprint refuses it before loading, from the save's
prefix for the load list, with the message that a different development build
made it. A developer may force such a file open to debug it (the tools'
`--allow-other-build` flag or `STA64_ALLOW_OTHER_BUILD=1`; the in-game load
list refuses by default): only the fingerprint check is waived, the file must
still be in this build's format and parse with it, and the load logs both
fingerprints and warns that the game may diverge. At the beta the
numbers move per change again.

**V2. A save is its own container with its own version number.**
A fixed header, readable for the load list without parsing the rest: magic,
container version, the snapshot and replay formats and seam revision it
holds, the sim fingerprint (container version 5; see V1's amendment), an
informational build id, the content hash and provenance, profile,
install and mod key, the map path and a hash of the map file, game kind,
seats, options, seed, local seat, tick, play time, the time it was made and
the player's description; for a mission also the campaign book digest, the
mission, the script path, one hash over the script and every file it
included, and the converter version of a converted script. Sections follow:
the sim snapshot, the controllers' state, the client's state and, for a
mission, the journal (V4). The container number moves independently of the
snapshot, replay and protocol numbers.
*Rejected:* appending fields to the snapshot (every resync and bench file
would carry them); a JSON sidecar beside a snapshot (two files that can be
separated).

**V3. Where saves live and what they may contain.**
One folder, `saves/` in the user data directory; every save is listed, those
this install cannot load greyed out with the reason. File names are
generated; the description lives in the header. Writes are atomic. A save
holds game state only (positions, labels, orders, command arguments, as
snapshots and captures already do), never script source, text files,
strings read from game files, map data, movies, images or any other asset;
those are referenced by path and hash and read from the player's install at
load (ADR 0003). No thumbnail in v1.
*Rejected:* a folder per mod (a save already names its content, and the list
can explain a refusal); a thumbnail (an image rendered from game art in a
file players share).
*No thumbnail in v1: accepted by the project lead on 2026-11-27; the
repository owner's decision is pending.*

**V4. A mission's script state is restored by re-running it, not by serialising Lua.**
A mission save carries the game's full journal from tick 0 (the replay, plus
every input the client gives the script). Load builds the game from tick 0
without drawing it, runs the sim with the mission script and the AI attached,
checks every command they issue against the journal and every digest against
the recorded one, and hands over to the player at the saved tick. Any
difference refuses the load; it never continues on a state that differs.
Mission saves are not enabled until (a) every client answer to a script
travels in the command stream (SIM-61), and (b) a measurement shows the
installed and converted missions issue the same commands in two separate
processes (Lua seeds its string hashing per process).
*Rejected:* serialising the Lua state (no persistence in Lua 5.3; would need
a patched VM and a persistence table for every binding, and would tie saves
to the VM's internals); a state contract declared by the script, as the
original missions do (possible later as a faster load for converted
missions, since STA64 writes the converter; it cannot cover hand-written
mission scripts).
*Accepted cost:* load time grows with the time played.
*Re-run over serialising Lua: accepted by the project lead on 2026-11-27; the
repository owner's decision is pending. Open questions 1 and 2 below were
decided with it.*
*Amended 2026-12-15 (status of the conditions; proposed in the pull request
that adds V8 to V10):* mission saves are built and enabled (#1654, #1655).
Condition (a) holds: every client answer to a script, and text typed for a
script, is a command in the journal (the purpose of SIM-61, met by the
mission reply and mission text commands of #1654). Condition (b) holds for
authored scripts: ADR 0012's patched Lua gives traversal in insertion order,
so the per-process hash seed no longer orders anything, and a test runs
authored hazard scripts in two processes (#1303). The same check over the
installs' converted missions has not been run; it stays the first done-when
of LUA-43. Until it passes, a mission whose re-run differs is refused at load
as above, never continued. The journal of a mission save holds a digest for
every tick; the mission's controller record is the trace of what the script
and its AI seats issued on each tick (commands and AI requests), and the
re-run is checked against both.

**V5. Skirmish controllers are saved as data.**
The skirmish AI and the mission AI hub (per-seat flags, loaded plans by file
name, the pending replan) are serialised into the controller section and
restored so the game continues as an uninterrupted one would.
*Rejected:* new controllers after a load (they plan afresh, so the game
diverges from the one saved).
*Amended 2026-12-15 (proposed; answers open question 3):* the mission AI hub
is not saved as data. It is rebuilt by V4's re-run: the plan loads and AI
switches the script asks for are in the mission's trace and are checked
against the re-run on every tick, as #1654 does. V5's data record stays for
the skirmish AI and any controller that does not run under a mission.

**V6. Multiplayer save is not part of this decision.**
ADR 0005 N2 already keeps it out of scope. It would need every peer to agree
on the save's content and the host's controllers to survive a reload (the
problem N5 names for resyncing the host), which V4 and V5 solve for one
machine first.

**V7. Saving is refused where the state cannot be restored.**
In a networked match, in replay playback, as an observer, and while a
cineractive or movie plays or a script waits for a player answer, the menu
shows Save as not allowed with the reason. The originals have a "save not
allowed" state (read from data: a menu caption key). A mission script's own
switch (the Armada I and II calls that disable and enable saving, and the
Lua loader's save property) also shows Save as not allowed while it is off.

**V8. A mission's script state comes back by the re-run only.**
*(Proposed 2026-12-15; the save buffer's place decided by the project lead 2026-12-15.)* Nothing of the mission runtime is serialised: not
the Lua state, and not the runtime's own records (objectives, timers,
monitors and hooks, the per-handle field store, cineractive and presentation
state, the script's random stream, the save buffer of V9). Each of them is a
function of the script and the files it included, the map, the content, the
seed and the journal, and V4's re-run rebuilds it. To keep that true:

- The runtime reads nothing that is not in those inputs: no clock, no
  file other than the script's own (named in the save's mission identity),
  and no value that differs between clients (a call that would need one, such
  as a camera projection, answers a fixed value). This is also what lockstep
  needs (ADR 0002, ADR 0005).
- A pull request that adds a record to the runtime adds a test that saves a
  mission part-way, loads it through the re-run and finds the record as the
  uninterrupted run has it.
- A record the re-run cannot rebuild is a sim record (V10) or is refused.

*Rejected:* (a) callbacks in the original's style, where the script saves
its variables and the runtime serialises its records: it restores only what
a script chooses to save (no stock Roots mission saves anything, and a
converted mission's variables are Lua locals, not a list), hooks and timers
hold Lua functions the runtime cannot write, and every record would need its
own versioned format. Kept as a possible faster load for converted missions
later (V4). (c) serialising the Lua state: as V4 says; mission bindings hold
Rust state no Lua persistence library can write, and saves would depend on
the patched VM's internals (ADR 0012).

**V9. Script save calls keep their rules; their data lives with the script.**
*(Proposed 2026-12-15; resume and the save buffer decided by the project lead 2026-12-15.)*

- *Lua loader (Fleet Operations, Roots):* the save object's write calls
  (string, number, boolean), its position and its overflow answer, the commit
  call, and the load object's load and read calls behave as in the loader:
  same encodings (a number is stored as a 4-byte float), same buffer size,
  same answer when a write would overflow, an empty buffer before the first
  commit. The committed bytes are a runtime record (V8), so a loaded mission
  reads what it last committed. **Change from the original:** no hidden craft
  are spawned or removed to hold the bytes, so a commit changes no unit count
  or handle.
- *Resume:* the script's resume method is not called after a load. The
  script continues in its uninterrupted state, and a resume method was
  written to rebuild state in a new Lua state, which would duplicate timers,
  hooks and objectives here. **Change from the original:** a loaded mission
  keeps its script state, where the loader starts it over.
- *Mission DLL save callbacks (Armada I and II):* converted missions do not
  use them; the converter drops their registration and the engine-side save
  primitives answer success, as today. Their variables are Lua state (V8).
- Both changes are recorded as behaviour changes in the pull request that
  implements them (LUA-45).

**V10. Shared game data a mission changes is simulation state.**
*(Proposed 2026-12-15.)* When a mission changes data that is not its own
during a match (a class's values or build list, a class's name, the map's
bounds, as the project lead ruled on 2026-12-15 that missions may), the
change is a per-match override held in the simulation: made only through a
command the script issues, in the digest, in the snapshot and in the
journal; never held in the runtime or the client. It is therefore in a save
twice over (the snapshot and the re-run), in replays and in a resync, and V4's
check catches a re-run that differs. Any later kind of mission-made change to
shared data follows the same rule (SIM-83).

## Consequences

- A loaded game must continue the replay log from tick 0 (for a skirmish save
  the journal is kept as well, so a capture of a loaded game still replays).
- A save of a game that was itself loaded is just a later save of the same
  journal.
- Round-trip tests become part of the done-when of every save step: save at
  tick n, load, run to tick m; the digest and the controllers' commands equal
  those of an uninterrupted run. Refusal tests for each mismatch named in V1.
- A container, snapshot or replay change that touches saves runs the
  ordinary pull request checks; `full-ci` is for platform risk only (AGENTS.md,
  "Finishing"; a file format as such is not one). Until the beta, V1's amendment
  applies: no compatibility work for older saves, the container number still
  moves when its form changes.
- A mission save is as long-lived as its script: a changed script, include or
  converter version refuses the load (V1), so converting an install again
  after a converter update makes its mission saves unloadable.
- Mission load time grows with the time played (V4); the load shows progress
  and can be cancelled.
- Importing the original games' saved games (WORKPLAN CON-40, CON-57) is a
  separate track; nothing here depends on it.
- Campaign progress keeps its own file; finishing a loaded mission applies its
  result as finishing it unloaded would.

## Not in v1

- Mission saves in multiplayer (V6), and a bound on mission load time
  (checkpoints of the runtime, or the script-declared state rejected in V4 and
  V8 as a faster load).
- Calling a script's resume method after a load (V9).
- Holding a Lua loader script's save data in hidden craft (V9).
- Autosave, quicksave and save slots bound to keys.
- Loading a save in another STA64 version or with other content (V1).
- Multiplayer save and load (V6).
- Thumbnails (V3).
- Saving during a cineractive, movie or scripted wait (V7).
- Reading the original games' saved games.
- Cloud or cross-machine sync of saves.

## Open questions

1. V4 (b): if the measurement shows commands depend on per-process hashing,
   is fixing the seed in the bundled Lua build acceptable, or do mission saves
   wait for the script-declared state of the rejected alternative?
   **Decided 2026-11-27 (the project lead; the repository owner's decision is
   pending):** fix the seed in the bundled Lua build first, measure again, then
   decide.
2. Is a load time of minutes for a long mission acceptable for v2, with a
   progress display, or is a bound on it a condition for enabling mission saves?
   **Decided 2026-11-27 (the project lead; the repository owner's decision is
   pending):** acceptable for v2 with a progress display; a bound is revisited
   once the load time has been measured end to end.
3. *Answered 2026-12-15 by V5's amendment (proposed): the hub is rebuilt by
   the re-run and checked against the trace, as #1654 built it.*
   V5 and V4 on the mission AI hub: V5 serialises the hub (per-seat flags,
   loaded plans by file name, the pending replan) into the controller
   section, while V4's re-run from tick 0 rebuilds it with the script. Is the
   hub's record kept (and checked against the re-run state at the hand-over),
   or is V5's hub clause amended to "rebuilt by the re-run"? Until decided,
   the WORKPLAN rows hold to V5 as written. Raised by the review of the save
   packages' WORKPLAN rows (#1315).
4. Matches whose map has no file (a generated random map, an unsaved map
   started from the editor) have no map path and file hash for V1 and V2, and
   V3 keeps their map data out of a save. Until decided, saving them is
   refused with that reason. One option that fits V3: record the generator's
   inputs as game state in the header and regenerate the map at load.
   Raised with question 3. Still open; such matches are still refused.
5. *Answered 2026-12-15 by the project lead (V9):* a script's resume method is
   not called after a load; the deterministic re-run restores the script's
   state. Recorded as a behaviour change versus the original loader.
6. *Answered 2026-12-15 by the project lead (V4, V6):* mission saves stay
   available before the installs' converted missions have passed the
   two-process check (LUA-43); a re-run that differs is refused at load.
7. *Answered 2026-12-15 by the project lead (V8, V9):* the loader's save
   buffer is kept with the script's state, a runtime record that the re-run
   rebuilds; it is not a simulation record.

## Evidence since the first draft

Facts gathered after the first draft. Up to 2026-12-14 they changed no
decision; the 2026-12-15 items led to V8 to V10 and the amendments under V4
and V5.

- **Sim state (PR #1307, merged 2026-11-27).** A tests-only change
  (`crates/sta_sim/tests/save_round_trip.rs`) runs authored scenarios
  (navigation round obstacles, a formation group, queued orders, combat across
  the save point, random-number state, production, resources, the stuck-order
  watchdog, visibility, one long mixed run) three ways: uninterrupted, by
  snapshot into a fresh sim, and through a file. It found no sim state lost
  (its own runs, about 15 s for the file). It does not cover controller state,
  mission Lua state or client state.
- **Mission Lua (issue #1300, PR #1303, merged 2026-11-27).** An experiment with
  authored scripts showed mission Lua is not reproducible from one Lua state to
  the next (table traversal order, sort ties, weak tables, printed references).
  PR #1303 makes it reproducible by vendoring and patching the Lua runtime
  (ordered traversal, stable sort, no weak tables, stable reference printing).
  This is a precondition for re-running a mission on load (V4 b). It has its
  own ADR, 0012 (proposed).
- **Skirmish AI.** *(2026-11-27)* Its state had no serialisation, and its
  folder was under an open claim of the repository owner. *(2026-12-15)* The
  repository owner added it in #1654 (`sta_ai` `skirmish/save.rs`), with
  repairs in #1664 and #1670.
- **Mission saves (#1654, #1655, 2026-12-06 and 07).** Built as V4 says; see
  "What STA64 has now" in the context and V4's amendment. Tests on authored
  scripts: `crates/sta_mission/tests/catch_up.rs` (a saved mission restored
  through the re-run, and a differing trace refused).
- **The originals' mission saves (static, 2026-12-15).** Summarised in the
  context. The research notes stay outside the repository (ADR 0003).
