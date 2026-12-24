# ADR 0013: Presentation is data; Armada II Refit is a mod

- **Status:** proposed (merged in #1930 on 2026-12-14 and marked accepted in
  #2191; set back to proposed on 2026-12-24 because the decision is still open)
- **Date:** 2026-12-13
- **Deciders:** Cedric and Tammy. The decisions change mod-facing files and
  amend ADR 0004 (D11, D12) and ADR 0008 (H5), so both approve. Accepted when
  both approve the PR that merges this file; not binding before.
- **Relates to:** [ADR 0003](0003-clean-room-content-policy.md);
  [ADR 0004](0004-modding-v1.md) D3, D4, D7, D10, D11, D12 and "Not in v1";
  [ADR 0008](0008-stock-hud-aspect.md) H1, H5, H7. It replaces a draft of
  2026-11-28 ("Looks, themes, and Armada II Refit as a mod"), which was never
  opened as a pull request or merged.

## Context

STA64 draws every part of the game in one of two "looks". A render switch
chooses between the original drawing of the mounted profile and a procedural
one taken from Armada II Refit (shield shells, ray-marched explosions and
nebulae, procedural planet surfaces and weapon shots, lit hulls, post
effects). A UI switch chooses between the install's HUD and menu sheets and
an LCARS-style HUD and front end. The player sets them (the "LCARS interface"
option and the `ui_profile` setting, `--lcars-ui`, the F7 key,
`STA64_RENDER_PROFILE`); a mod can ask for one with `[Mod] UiProfile=lcars`;
Native content gets the Refit side by default. Where no original drawing
exists yet, the Refit drawing stands in under both looks.

This has three problems:

- **A look is nobody's statement.** A mod author cannot say "my shields are
  drawn this way, my HUD that way"; they can only accept or refuse a whole
  look, and the player can override them. The rule STA64 follows elsewhere is
  that content decides and the player chooses only where content is silent
  and more than one reading is defensible (ADR 0008, "Position").
- **The Refit data is tied to stock objects.** The procedural parts are
  tuned by sidecar recipe files (surface recipes keyed by texture, nebula
  recipes keyed by ODF, one ordnance file with a section per weapon) that
  carry stock lookup names and hand-picked values per stock object. Some of
  those values say again what the object's own ODF already says (colour,
  size, light), and may disagree with it.
- **Refit is one mod among many, built in.** Armada II Refit is first-party,
  MIT-licensed content. Shipping it inside the engine makes it the default
  presentation of STA64 itself, and mixes per-object tuning of the stock
  games into the engine repository.

The ODF format already carries what a presentation needs: typed keys,
`#include`, and the self-include of D11 by which a mod overrides one key of a
stock definition. The originals use layout ODFs for some of their own screens
(the Admiral's Log reader, LOG-A, reads one). Most of today's Refit
parameters are global constants, the same for every object; only nebulae,
planets and weapon shots are tuned per object.

## Decision

**P1. There is no look and no player presentation setting.**
The engine has no Stock or Remaster look and no setting, command-line flag,
key or environment variable that chooses one. What each part of the
presentation draws is chosen by content, part by part. Machine and window
settings (shadow and post quality, cursor scale, the HUD fit of ADR 0008 H7)
stay the player's; content can switch a feature off, never raise a quality
setting.

**P2. Presentation is ODF data, and render-only.**
A `<part>Style` key picks the technique for one part (`shieldHitStyle`,
`explosionStyle`, `shotStyle`, `nebulaStyle`, `hullStyle`, …). `"stock"`
means the mounted profile's original rule; any other value names a technique
(`"shell"`, `"volume"`, `"lit"`), never a mod. Parameters of a technique are
keys named `<part><Param>` in the ODF format's camelCase. Every new key gets a
key file in `docs/data/odf/`: a style key's default is `"stock"`; a parameter
has no default in code (P7), and its file says so. Unknown keys and style values
are reported by `check-pack` (D7) and ignored. No simulation system reads a
presentation key; presentation is outside the D10 digest, and peers with
different presentation play together.

**P3. Per-object presentation keys live in the object's own ODF.**
Nebula, planet, moon, asteroid, unit, weapon and explosion ODFs carry their
own style and parameter keys. A surface is described in the ODF of the object
that names the texture or model; a rock part inside another model is listed,
by indexed keys, in that object's ODF. No file keyed by texture or by another
file's name remains.

**P4. One engine-wide presentation ODF holds the defaults.**
`sta64_presentation.odf`, by convention in `odf/system/` and found by name
through the mod chain like every ODF, sets the `<part>Style` defaults, their
parameters and the roots of the HUD and menu layouts (`hudRoot`,
`menuRoot`). Where no presentation ODF exists anywhere in the chain, every
part draws stock.

**P5. Precedence.**
For each key the first source that sets it wins:

1. the object's own ODF, resolved through the mod chain with D11;
2. the presentation ODF, resolved the same way with its includes;
3. a value derived from the object's existing keys, where the style defines
   one (colour from the light colour key, size from the radius key);
4. for a style key, the stock rule of the mounted profile. A parameter has
   no fourth source: if no data sets it, `check-pack` reports it and that
   part draws stock (P7).

No player setting sits in this chain.

**P6. Shared keys are never overwritten.**
Keys that say *what* is drawn (colour, size, duration, light colour and
falloff, rotation, effect radius, which explosion or shockwave ODF) always
come from the object's existing ODF and are read by every style. A style
never overwrites them, and the presentation ODF cannot set them (`check-pack`
reports an attempt). A style parameter is a new key only where no existing
key says the same thing; where the existing key does not fit as it is, the
parameter is a scale on it (`shotWidthScale` times `radius`). A style may read
a key that has no effect in the original engines (`shotColor`) only where that
key's file in `docs/data/odf/` says so.

**P7. Style parameters live in data; STA64 ships versioned, frozen presets.**
The engine holds no tuned values for non-stock styles: no parameter default
in code. Every parameter a non-stock style uses must come from data (P5); a
part whose style lacks one is reported by `check-pack` and draws stock. A mod
therefore never depends on a value it cannot read in a file.

STA64 ships generic preset ODFs that set a style for every part and spell out
every parameter of every style they choose, with values taken from today's
global Refit constants, tied to no stock object and carrying no stock names.
The spelled-out values double as documentation of each style. A preset's name
carries a version (working name `sta64_preset_v1.odf`). Once a release ships
it, a preset is frozen: retuning ships as a new version beside the old one,
and a mod keeps its picture until its author switches. Presets are STA64's
own generic data, so a mod may also copy one into its own folder and drop the
include. A mod opts in with one line in its presentation ODF, or picks parts
with a few lines:

```
// odf/system/sta64_presentation.odf, in a mod
#include "sta64_preset_v1.odf"
selectionStyle = "stock"      // one part back to the original rule
shieldHitMist = 0.5           // one parameter changed
```

STA64's Native content and its test content draw stock unless their own
presentation ODF includes a preset. A mod has one `ParentMod`, so opting in
cannot mean "be a child of Refit"; a preset is how any mod, on any parent,
opts in.

*Amended before acceptance (2026-12-14, Cedric): parameter defaults moved
from code into the versioned presets, so that no mod depends on constants in
STA64's code.*

**P8. Armada II Refit is a separate mod.**
Refit's per-object tuning, its LCARS HUD and menu layouts and its menu scene
leave the STA64 repository and release. Refit becomes a mod in its own
repository, mounted as a mod folder with an `info.ini` naming its
`ParentMod`, never copied into a game's `Data/`, so the original game in the
same install keeps working. Its ODFs include the stock ODF of the same name
(D11) and set only the keys Refit adds or changes, never a stock value:

```
// odf/<a stock object's own name>.odf, in the Refit mod
#include "<a stock object's own name>.odf"   // the next version down
nebulaStyle = "volume"
nebulaCoverage = 0.5
```

STA64 keeps the mechanism, the styles and the generic presets, and ships no
presentation data for stock objects.

**P9. HUD and menus are layout ODFs.**
One ODF per panel or screen: rectangles `x y w h`, anchors, lists as indexed
keys, children named by ODF name, themes by inheritance (D11). Behaviour stays
in code behind a closed list of widget kinds (`panelKind`); layout ODFs place,
size, colour and name art only, with no expressions or conditions. Without
`hudRoot` the stock sheets are drawn as ADR 0008 H1 to H3 state; without
`menuRoot` the stock shell is drawn.

**P10. Shaders are the only non-ODF presentation files.**
A new technique is a `.wesl` shader shadowed by path (D12), selected and
parameterised from an ODF (`shieldHitStyle = "custom"`,
`shieldHitShader = "mymod_shell.wesl"`, indexed float parameters). It stays
developer-only and unstable, with no versioned contract.

**P11. An ODF an original engine reads stays plain.**
An ODF that an original engine reads (a game's `Data/`, or a mod folder an
original engine mounts) gets plain `key = value` lines only. It never
`#include`s a file that only STA64 provides, and never includes its own name,
since self-include is STA64's. STA64-only files and STA64-only mod folders may
do both. Evidence that the original engines ignore unknown ODF keys: read
from data (installed mods carry keys the engines do not read), not measured
per lineage (open question 2).

**P12. The old switches and recipe files are retired.**
Removed: the render and UI look switches, the "LCARS interface" option and
`ui_profile` setting (a stored value is dropped on load with one log line),
`--lcars-ui`, F7, `STA64_RENDER_PROFILE` (a set variable logs one warning) and
`[Mod] UiProfile=lcars` (an error that names the one-line preset include;
`UiProfile` values choosing a stock family stay). The surface, nebula and
ordnance recipe files are no longer read; `check-pack` names leftover ones.
While the subsystems move over, two interim presentation keys stand in for
the switches; they are deleted with the last switch.

## Alternatives considered

- **Look files** (`.look`, one per look, chosen by a mod or the player):
  keeps "look" as a concept and adds a file type beside the ODFs; rejected for
  P1 and P2.
- **An `info.ini` line naming a presentation pack** (`UsesPack=`): one line
  for authors, but a second mechanism beside ODF inheritance, and a pack is
  a whole look again; rejected for P4 and P7.
- **A player look-pack setting**: lets the player override the author, which
  is what P1 removes; rejected.
- **Shipping Refit inside STA64 as presentation ODFs, with per-object tuning
  bound to stock objects through an alias table in code**: keeps today's
  picture by default, but builds Refit into the engine and needs a table of
  stock lookup names; rejected for P8.

## Consequences

**Gained**

- An author states each part's presentation in the files they already
  write, with one include to start from; no player toggle overrides them.
- Every value a mod's picture depends on is in a file it can read: a preset
  lists all parameters of its styles, and a released preset never changes.
- One precedence rule for every part. A shared key such as a weapon's colour
  means the same thing in every style.
- STA64 carries no per-object tuning of stock objects and no stock lookup
  names for presentation (ADR 0003).
- Refit is developed as an ordinary mod, the reference user of the
  mechanism, and is subject to the same rules as every other mod.

**Lost or accepted**

- Today's hand-picked Refit colours go: gas, shot and other colours now come
  from the objects' own keys, so Refit with the mod mounted will not match
  today's picture exactly.
- Native content and STA64's tests no longer get the Refit picture by
  default; they draw stock unless they include the preset.
- Without the Refit mod, stock objects get a preset's generic values, or
  stock; per-object nebula, planet and weapon tuning comes only
  from a mod.
- Presets are long, since they spell out every parameter, and STA64 keeps
  every released preset version; a style that gains a parameter needs a new
  preset version to use it.
- Layouts are verbose: a full HUD is some dozens of small ODFs. Base panel
  ODFs, indexed lists, a theme ODF and a `check-pack` tree dump keep it
  manageable.
- The Refit picture is checked only where the mod and an install are
  present; CI tests use test mods with invented names.

**Work**

Packages, added to WORKPLAN by a later PR once this ADR is accepted: the
presentation ODF mechanism with the player inputs removed (a seam); the Refit
mod repository and test install, beside it; recipe files becoming ODF keys
with shared-key derivation; scenery; weapons; impacts; specials; hulls,
shadows and post; the layout ODF format and theme; the HUD as layout ODFs;
menus as layout ODFs; quality-of-life folds; deleting the switches. Their
order against the alpha is decided when they are planned.

## Open questions

1. **Preset name and shape.** One preset file per version, or one per area
   (scenery, weapons, impacts, …) that a whole-set preset of the same version
   includes, so a mod can opt into one area with one line.
2. **The original engines and unknown ODF keys** (P11): one check per
   lineage before the handbook promises it.
3. **Native HUD and menus.** What Native content draws with no `hudRoot` or
   `menuRoot`, given it has no sheets of its own; possibly a generic layout
   set with invented names that the preset names.
4. **Refit on Fleet Operations and Roots.** The Refit mod names one
   `ParentMod`; whether variants for other parents are separate mod folders.

## Changing this ADR

Once accepted, through a PR that edits this file, states which decision
changes and why, and is approved by both Tammy and Cedric, with a dated
amendment note under the decision.
