# A2/FO stock HUD from CFG and SPR (UI-18, #371)

Status: implemented; the UI-18 issue is closed, as is UI-26 (live station queues, #851). Statements below that name UI-26, per-unit crew/energy or the hover bar as missing describe the state at the time they were written; per-unit crew and energy and the hover bar have since landed (see "Mouseover InfoBar"). Visual comparison against original reference frames stays a manual check.

Implements accepted modding decisions D1/D2/D3/D5. UI-17 (#370) is merged.
The stock renderer consumes the mounted local race's interface CFG and selected
GUI SPR table (the race table first, then the global gui_global.spr table; see GUI_BUTTON_SPRITES.md). LCARS restores the existing
Refit layout/grid. Gameplay/capability/command handling remains shared.

Which cfg keys the HUD code uses by name, panel by panel, is in the generated
[audit](STOCK_HUD_CFG_AUDIT.md) (UI-48); regenerate it with `tools/hud_cfg_audit.py`.

## Design before implementation

- `stock/layout.rs` is the pure view of resolved GuiLayout: case-insensitive
  access to typed panel facts and generic keys, canvas-to-screen x/y scaling,
  local/absolute element rectangles, info variants, background pieces and
  palette geometry. No minimum sizes, sorting of info heights, recentering or
  fixed LCARS margins are applied to authored stock rectangles. Drawing a zero
  width/height rectangle is disabled; offsets such as infoBarOffset still use
  x/y even when their size is zero.
- Native A2 evidence is retained in docs/UI_PROFILES.md and the private
  probes/ui17/native-a2-hud.json bundle. Background Size is a count, default
  zero: pair key_<n> with configured-sprite.<n>, never draw all discovered
  entries or synthesize a full panel for count zero. GUI resource IDs are
  0 crew, 1 officers, 2 dilithium, 3 latinum, 4 metal, 5 biomatter; live stock
  vector indices remain their existing canonical 0..3.
- Info variant 0 is no selection, 1 normal single / group up to eight, 2
  builder / larger group. The same CFG supplies names/classes, wireframes,
  bars, multi-selection cells and infoBarOffset. This is separate from
  LCARS's Low/Middle/High enum.
- Generic GuiImage nodes reuse the current GUI atlas decode/crop/cache and
  selected-table/global priority. Static panels use explicit frame indices.
  Wireframe images may explicitly use the existing shared sprite table; GUI
  button/panel lookup is not silently broadened. Missing art keeps a useful
  text/colour fallback and never crashes.
- Stock HUD children hang under the existing HudRoot, retaining game-flow
  visibility and the projecting UI camera. Replace the legacy body only when
  a supported stock profile and valid authored layout are active. Values patch
  existing nodes; structural/skin changes rebuild. Commands and group cells
  use the same GridCell/GroupTile and existing press/action handlers.
- RadarRoot keeps its own feed/state/fog/input lifecycle. Its stock branch
  builds the configured minimap pieces/display/filter areas; radar positions
  scale to the actual display size. Keep one RadarSquare; do not reparent it
  outside its owner or duplicate blips/interaction. Theme/profile/layout
  changes recreate children while retaining root metadata and radar state.
- Race CFG resolution uses mounted files, own/earlier-include precedence and
  existing aspect variants when supplied. Removing/changing a race must not
  retain another race's old layout. Authored zero-size FO cinematic panels
  stay disabled. No originals are edited to adapt resolution.
- Palette size/gap/position comes from CFG. Command ODFs (`allcommands`,
  preferredPosition, buttonName, menu) supply authored metadata for implemented
  commands. Existing action capability gates and targeting/build rules stay
  authoritative. Do not expose enabled unsupported gameplay actions.

## Stock Armada II executable audit

The clean Armada II 1.1 executable and Heroic data supplied the reference.
STA64 reads the panel positions and sprite names from the mounted CFG and SPR.
The following rules apply to the Armada II presentation profile.

| Element | Rule STA64 follows (grade: read from the executable, static, unless marked) |
| --- | --- |
| Selection height | A single non-planet object takes the tall card only when it carries the shipyard class flag, which starbases inherit. A research station has a production queue and still uses the medium card. |
| Group | The medium and tall group cards share the same slots: eight on the medium card, sixteen on the tall card. Each slot draws a wireframe and its health gauge. A sheet can add captions through its own name rectangles. |
| Health gauge | Both single cards place a health bar; hull sets the fill width. A craft's operating shields shade the bar from red to green by charge, and it is blue when shields are offline or empty. STA64 preserves authored tint overrides and binds the gauge's tooltip to hull integrity. |
| Subsystems | The subsystem text supplies the rounded health value. STA64 shows the number without a percent sign and uses the same stock font sizing as crew and officers. An unavailable subsystem displays a dim zero. CFG rectangles can hide a row. |
| Construction rig | The rig inherits the producer's single-card path. Its medium card keeps a striped meter at `infoSingleConstructionArea`, with an active fill from its current construction job. |
| Hover strip | The strip accepts craft and draws hull, shield and energy values and a whole crew count. STA64 displays the same rounded values without percent signs in this strip. Not established: the exact rule that chooses name versus class. |
| Resource strip | Six rectangle and tooltip definitions are loaded. Their visibility and positions come from the faction's resolved sheet. |
| Persistent controls | The button panel starts collapsed, and one flag gates the menu, help and palette row. STA64 draws CFG controls and disables actions whose game systems are unavailable. |
| Minimap and cinematic viewport | Both use the faction's authored frame and display region. The native minimap's event-location marks still need an event feed. Native footprint and live inset behavior need a runtime comparison (not established). |

The standalone data mount accepts a copied CD folder with `odf`, `bzn`,
`game_cfg.h` and `misc/gui_glob16x12.cfg`. This lets tests use the CD assets
without inheriting a separate host install's ODFs or UI files.

## Scope and proof boundaries

Top-right full menu functions (UI-20), production queue views (UI-26), per-unit
current crew and future resources are not fabricated by a new presentation. Show supported live values and record unavailable
fields explicitly. A CFG can hide its own element; no gameplay is disabled
merely by choosing a HUD or platform.

Synthetic layout/art/state/input tests, installed CFG/SPR/command read checks,
real windowless GPU frames at several resolutions, desktop regressions, strict
Clippy/workspace and Android library checks precede an optimized manual build.
Native visual acceptance is separate; no full original-game equivalence, APK
or device claim is inferred from these tests. Original game data, accepted
builds and December desktop-alpha scope remain protected.

## Implemented presentation

The stock body uses CFG resource/info backgrounds and their numbered SPR crops,
resource flags and native resource IDs, single-selection name/class/hull/shields,
selectable group icons, and the authored minimap display and filter rectangles.
Race changes clear stale layouts; an unsuffixed configuration selects the closest
available canvas aspect, while explicitly suffixed configurations remain authoritative.
Numeric fields and bars update existing nodes. Switching to LCARS retains the HUD
root, its camera and visibility, current selection and armed commands.

Command ODFs are loaded through the existing layered ODF resolver. Their button,
menu, tooltip and colour fields decorate only actions the shared capability model
already supports. The palette matches `source` and `sourceNot` against the resolved
unit flags. `sourceTypeOr` accepts any listed source instead of requiring all of
them. The same source check filters recipients when the player issues the command.
Armada II's producer classes default `alert` on when omitted, so construction rigs,
evolvers, shipyards and other producers can open the AI menu. Explicit `alert = 0`
and the individual movement and special-weapon autonomy flags still apply.
The static A2 bar compacts commands by command-type priority;
`preferredPosition` is a secondary ordering hint for ties. The original's sort does not
specify the order of equal priorities, so that tie policy is an explicit STA64 adaptation.
Visible rows extend upward from `popupPaletteYA`. Long lists use previous/next
pages rather than inheriting the LCARS build-list limit. Menu and paging actions
change presentation only; build, targeting, stop and formation actions still use
the shared HUD handlers.

Original behaviour followed (read from the stock A2 executable, static; the
instruction-level notes are kept outside the repository): the standard
background count with `default_sprite` and `.n` / `_n` pairing; independent
canvas scaling of rectangles; minimap, resource-ID and selection-panel
variants; palette configuration with upward static rows; command metadata,
command-name mapping and the static command-type priority; five same-slot
craft wireframe layers named `<basename>w1` through `w5`, and the noncraft
`_s` form.

These are static findings, not original-engine runtime or Fleet Ops equivalence
claims. Evidence bundles and captures remain outside the repository with the
local probes; no proprietary assets or executable code are redistributed.

## Verification and remaining acceptance

Run the client tests with the repository's two-job, low-priority Cargo policy.
The optional installed-data GPU fixture is
`ui::hud::stock::gpu::installed_stock_hud_renders_on_gpu`:

```sh
export STA64_GPU_TESTS=1
export STA64_TEST_ROOTS_INSTALL=/path/to/roots
export STA64_TEST_ROOTS_MOD='STA2 Classic'
export STA64_HUD_CAPTURE_DIR=/path/to/capture-directory
# cargo test -p sta64_ui --lib installed_stock_hud_renders_on_gpu --jobs 2 -- --nocapture --test-threads=1
# Repeat with STA64_TEST_ROOTS_MOD=FO4. The HUD profile comes from the install.
```

The fixture renders offscreen, without creating a window or injecting input. It
checks actual atlas resolution, command art, live fields and captured pixels at
4:3 and 16:9. Missing hardware/opt-in is reported as a skipped proof, not Android
or native visual acceptance. Android library checking is separate from an APK.

UI-18 is closed; visual comparison against original A2/FO Roots reference
frames and command order for representative unit classes remains a manual check. Missing shared
per-unit current crew/energy data, UI-26 production jobs, UI-20 top-right menu backends, named font
selection and per-system damage-state wireframe colouring are not fabricated. The
selection panel composes the authored wireframe layers in one slot, with an `_s`
alternative on the first layer. System damage colours remain unavailable rather
than being inferred from overall hull health. Authored
zero-size cinematic areas remain disabled; a new 3D portrait renderer is outside
this change. The LCARS option restores the existing Refit layout and grid.


## Live feedback corrections

The first optimized candidate (`6f38386`) exposed two presentation faults that
synthetic component checks did not catch: wide-screen atlas pieces were
letterboxed by Bevy's default `NodeImageMode::Auto`, and small CFG text slots
shrunk the chosen bitmap font until lowercase ink was only a few pixels high.
The follow-up uses `Stretch` for authored GUI rectangles, matching native
independent-axis drawing. The installed-data GPU check now inspects pixels at
a known resource-panel join; the old capture has a black gap at that join.

Stock resource/info/filter labels use the mod's sprite font (UI-16, ADR 0007
T1) with the same readable minimum size (18 px) and no scalable-text override. Their authored position and width remain intact;
a short legacy text rectangle does not clip the line's font height. Existing
SPR fonts remain available to other consumers. The inspected Classic/FO4 CFGs
do not name individual font files, and native font parity is not claimed by
this readability correction.

The same live Classic map was checked read-only: the minimap's start position
and the world shroud colour agree with the mounted data. Those are separate
from the atlas/font faults; this HUD correction changes neither map projection,
sensor rules, fog rendering nor original textures.

## Starting personnel resource binding

After the shared #377 prerequisite, stock resource ID0 reads optional current
player crew from PlayerView; ID1 reads the existing live-actor officer census
and configured maximum. `resource_0`/`resource_1` rectangles, inherited
`resource_N_color`, `noCrew`/`noOfficers` and disabled rectangles govern the
rendering. No replacement positions, pools or caps are inferred by the HUD.
Unknown crew stays blank; authored zero is shown as zero. Integer formatting
uses Fixed bits rather than a float conversion, preserving large exact counts.

Setup retains the level of starting resources and the selected native MP officer row in GameOptions.
Captions use mounted `label.map` keys `sr_normal`, `sr_lots`, `sr_unlimited`
(Armada II family) and the authored
`ol_*` keys, with translated/literal fallbacks. These are the existing frontend
controls; full native frontend layout reproduction is outside this correction.
Crew production/regeneration and officer
queue reservations/admission remain separate missing gameplay systems.

The installed GPU fixture now loads actual mounted definitions and faction
starts into the shared simulation before building HudFeed. It checks crew and
officer source text against that view and native visibility flags, then captures
the real HUD. Classic Lots/Restricted adds a separate wide capture. This closes
the previous fake-player fixture gap; live gameplay/FPS acceptance is separate.

Verified follow-up: 446 client tests pass (one existing ignored), strict client
all-target Clippy, workspace/all-target and NDK29/API26 ARM64 library checks pass.
Five actual windowless GPU captures cover Classic and FO4 at 4:3 and
16:9 plus Classic Lots/Restricted. Classic source labels and pixels follow the
mounted setup data, for the normal and for the Lots/Restricted case; FO4 hides
both fields through its CFG flags. The lead inspected the captures. Private evidence lives
in `STA64-artifacts/probes/ui17/personnel-hud-*`. This is HUD rendering proof;
live gameplay readability/FPS and the broader UI-18 reference gate remain open.


## Resource text colour defaults

An authored `resource_N_color` (RGB or RGBA, including white, black or zero
alpha) wins through the existing case-insensitive CFG/include resolution.
When absent, each of the six native resource IDs has its own default text colour
(the table of defaults is in `resource_colour`, `ui/hud/stock/info.rs`; read from
the executable, static):

| ID | Resource |
|---|---|
| 0 | Crew |
| 1 | Officers |
| 2 | Dilithium |
| 3 | Latinum |
| 4 | Metal |
| 5 | Biomatter |

Classic does not author those overrides; previously its resource numerals
incorrectly inherited the generic theme text colour. FO4's authored palette
and per-faction overrides remain authoritative. The same widget supports both;
no game assets or simulation/resource values change.

Rule (read from the executable, static): each resource ID has its own default
text colour, applied to that resource's text; explicit CFG keys override it. This
does not claim original Roots execution. Notes are kept outside the repository.

Regression checks cover all six defaults, explicit per-ID CFG overrides,
include/case precedence and retaining tints across value updates. The installed
windowless GPU check inspects resolved Bevy text colours and searches the
Classic crew/dilithium/latinum slots for matching framebuffer pixels, so an
all-white capture can no longer pass solely because its values are correct.


## Mouseover InfoBar

The separate InfoBar now follows the visible/selectable actor under the map
cursor without changing Selection. It uses the same body/strategic picker as
selection and orders, after fresh HUD hit testing. Hover is cleared over UI,
outside the cursor/window, in menu scenes, for hidden/dying/nonselectable or
removed actors, and when there is no live match. The bar can appear with no
selection; when nothing is hovered it falls back to a single selected actor.
The selected detail card and command panel keep their own selected actor.

The selected panel's variant determines the origin:
`infoPanelArea_0/1/2 + infoBarOffset_0/1/2`. Native CFG text rectangles are
`hull`, `shields`, `crew_amt`, `energy_amt` and `shipName`; icon rectangles
are `icon_hull`, `icon_shields`, `icon_crew_amt` and `icon_energy_amt`.
Their GUI SPR names are `hull`, `shields`, `crew_amt` and `energy_amt`, resolved
through the selected GUI table, then `gui_global.spr`. Zero-area rectangles
suppress their own element. The authored CFG scales independently on both axes.

Hull, shields and energy show rounded whole percentages as bare numbers,
without a `%` suffix, following the user's stock reference correction; crew
shows actual current crew. Percentages derive from live current/max
pools, not definition capacities. Unknown
unit pools stay blank with their icons hidden; known zero stays zero. Hover
uses the authored `unitName` type caption; the selected-single fallback retains
its stable possibleCraftNames instance caption. The main card retains both
identity rows. `shipNameColor` controls the strip caption.

Native numeric/icon tints follow faction ODF `crewYellowStatus` and
`crewRedStatus` thresholds (STA64 uses 0.5 and 0.25 where the ODF sets none): strictly above yellow is green,
strictly above red is yellow, otherwise nonnegative is red. Negative status
is grey; a zero-capacity crew pool uses the native fully-crewed colour.
The existing A2FOCraftIdentity GUI palette commands are also honoured:
`systemIconHealthyColor`, `systemIconLowColor`, `systemIconCriticalColor` and
`systemIconDestroyedColor` for hull/shield/crew status, plus the independent
`specialEnergyIconColor`. The extension's healthy/low/critical boundaries are
strictly above 50%, above 25%, and positive through 25%; zero percent uses the
destroyed colour. Each missing palette command leaves its native fallback.
This reuses the existing extension interface and does not load its binary.
The info panel's crew value and icon take the same tiers, and `officerIconColor` colours the officers
readout. Subsystem icons and their value text take `systemIconHealthyColor`, `systemIconLowColor`,
`systemIconCriticalColor`, `systemIconDisabledColor` and `systemIconDestroyedColor`. Weapon icons take
`weaponIconColor`, `weaponIconLowColor`, `weaponIconCriticalColor`, `weaponIconDisabledColor` and
`weaponIconDestroyedColor` by the weapons system's state; a missing weapon key falls back to the matching
`systemIcon*Color`, then to the healthy tier, then to the native green. Each of these keys not set in a mod's
sheet is read from the same-named sheet one layer down.
No subsystem-disabled state is fabricated from the currently exposed unit pools.

Explicit numeric text and icon tint overrides may be supplied with these
**additional STA64 GUI CFG keys** (not claims of original-A2 commands):

```cfg
hull_color = 0 1 0 1
shields_color = 0 1 0 1
crew_amt_color = 0 1 0 1
energy_amt_color = 0 1 0 1
```

RGB/RGBA, inheritance and case-insensitive lookup follow the existing GUI CFG
parser. An explicit per-field value wins over the A2FO palette and native status tint
for that field and its icon. Original data is not edited. These optional presentation fields do
not change simulation thresholds or crew/energy mechanics.

The data prerequisite is merged #381: current crew and initialized energy are
shared UnitView values. No capacity is substituted for unknown current crew;
older snapshots preserve that unknown state. Crew spending/regeneration,
casualties and boarding remain separate gameplay work.

Rule (read from the executable, static): the info bar takes its text and icon
areas from the CFG and the name colour; percentages are shown as rounded whole
numbers (STA64 shows a bare number, without `%`, by decision, see
above); current crew is the actor's; status colours follow the race's thresholds.
White icon art requires tint. Private receipts are kept outside the repository.
This is static original-A2 evidence, not original Roots runtime acceptance.
The current bare-number presentation follows the supplied stock reference and
user direction. STA64 rounds to the
nearest whole percent.

Stock wireframes opt into linear texture filtering when resized. The sampler
is isolated in page and resolved-art caches; other GUI pictures and sprite
fonts retain their existing sampling. CFG rectangles and SPR crops are unchanged.
World selection gauges use projected model bounds with two-pixel height and
gap defaults; the Fleet Operations look has them six canvas units high, a
little above the box. Optional `selectionGaugeHeight` and `selectionGaugeGap` in the
resolved race GUI CFG are STA64-only pixel overrides (zero height disables
gauges); these are not claimed as original-A2 commands. See [display evidence](DISPLAY_FIDELITY.md).

Text/icon nodes persist across hover and value changes, following their HUD
root visibility. The integrated checks and optimized launcher are recorded in
the consumer PR; native live comparison and settled FPS remain a manual gate.

Command ODF `tooltip`/`verbose` and build-unit ODF `tooltip`/`verboseTooltip`
are preserved as authored keys until hover text is drawn. The mounted game's
`Dynamic_Localized_Strings.h` supplies the text first, through the existing
layered string-table reader. Only an absent entry falls back to STA64 language
text and then the ODF/source value; a present empty translation stays empty and
hides that tooltip. Missing build ODF fields retain generated build/cost/reason
text. Short and expanded tooltips follow the same rule, and retained tooltip
nodes use the current `Strings` resource after a game/language change. This
changes tooltip presentation only, with no new localization format or source
data edits (D1/D2/D5/D11).

An opt-in headless check loads the installed Stop command and native header,
then asserts both actual tooltip text nodes through the mounted I18n plugin:

```sh
renice -n 19 -p $$ >/dev/null && \
  STA64_TEST_ROOTS_INSTALL=/path/to/install STA64_TEST_ROOTS_MOD="STA2 Classic" \
  cargo test -p sta64_ui --lib --jobs 2 installed_command_tooltips_resolve_from_the_mounted_header -- --nocapture
```

This requires local game data, uses no OS input automation, and does not
establish pixel rendering or native hover acceptance. The executable used for
manual checks must contain tooltip commit `cf494a9` (merged in #417) or later;
the older `maximum-crew-a17ceb3` artifact does not contain this fix.
