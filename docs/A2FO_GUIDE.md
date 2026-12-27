# Guide comparison

[Guide rows](A2FO_GUIDE.csv) extend the [source matrix](A2FO_COMPATIBILITY.csv).
Join by ID to read the original source path, host, keys, nearest STA64
implementation and tests. [Field index](A2FO_FIELDS.csv) identifies module
and literal leads. The guide rows add PDF page numbers, constraints and
more recent evidence. An empty evidence cell retains the baseline evidence.
A page reference identifies the topic. Some defaults and supported values
come from the more recent source, especially where the book only lists a
module. The PDF is a local reference and is not part of the repository.

This is a comparison against STA64 1097712f3. The guide labels its
extension references 4ee2095. The source matrix uses A2FOExtensions
7eaa2c7. Preserve the original grades at cf6c30dc9 for comparison.
The current rows also include attached yards (#2346), submenu validation
(#2348) and the hybrid research path (#2284). Rows 60 and 69 are partial.
The shared queue and other hybrid methods remain outstanding.

### Ambient traffic (#2290)

Row 23 uses the A2FOSwarmSystem behaviour at 7eaa2c7. On pages 505–506
and 582–584 the guide describes three spacing passes. The stage 8 source
reduces that to two for 17–64 members and one above 64. The client checks
all pairs in the same definition on each pass. Pending visits reserve a
slot through arrival and dwell. A moving node carries each waiting member
by the change in its position. Independent animation channels and visual
parity in a crowded group still need comparison, so this row stays partial.

The numbered ODF records use `swarm#` with the index before the suffix.
Original executable evidence covers the absence of this extension from
stock engines. The client supplies it natively for Armada II descendants
and Native content under ADR 0004 D5. Armada I ignores the keys.

### Directional shield hover (#2223)

Page 538 describes the short and verbose keys in `Dynamic_Localized_Strings.h`
for each direction. The directional formatter in A2FOCraftIdentity appends
current and maximum strength. The two selected shield bar keys on p. 505
are independent. In `ui/hud/stock/shield_ring.rs` the entire track remains
a hover target even at zero charge. A remapped track reads the same facing
for its label and fill. Check both panel sizes with the original mod's
sprites, especially where neighbouring rectangular areas overlap.
This covers part of row 39. It leaves the grade partial.

## Additional checks

Rows 90–92 split the in-game editor behaviour out of the identity and
shield presentations. They apply to Fleet Operations content carrying
A2FOCraftIdentity overrides. See A2FOExtensions
`docs/native-object-editor-properties.md` and
`modules/A2FOCraftIdentity/object_editor_state.hpp`. The read path has
synthetic tests. The inspector exposes one shared maximum, while the
record accepts unequal maxima. Follow existing #1205 for safe write-back,
same-class craft independence, malformed data and old-map round trips.

The 92 rows contain 85 applicable behaviours and seven host-only entries.
Fourteen await manual verification (16.5%) and seven have equivalent
native paths (8.2%). Together that is 21 implementation candidates
(24.7%). Another 54 are partial (63.5%) and 10 missing (11.8%).
None has full acceptance across all applicable paths and profiles.
These are feature counts for this inventory, with no weighting for
runtime use. A successful parse or replay alone cannot establish parity.

## Guide boundaries and differences

* Pages 494–498 describe DLL selection and readiness. STA64 interprets
  legacy declarations from content. It does not need an extension loader.
  Verify inherited declarations and fallback separately from runtime effects.
* Pages 498–499 and 526 distinguish four independent balances from
  renamed stock resources. Reset on legacy reload and lack of mining or
  AI integration are documented limitations. Decide native save semantics
  explicitly before changing replay or save formats (#2292).
* Page 534 describes modes 4 and 5 as reserved. The newer
  `modules/A2FODirectionalShields/README.md` and shield source describe
  both hemisphere layouts. #2339 implements the latter. Test the orientation
  on moving units and keep independent per-object capacity edits under #1205.
* Pages 543–544 require the scalar point defence timer to gate a shot
  when numbered fields are absent. #2332 intentionally keeps ordinary
  profile timing in that case. Verify the Fleet Operations search and
  energy paths independently before changing stock behaviour (#2294).
* Pages 548–552 distinguish the intended shared queue from limited
  executor coverage. Do not publish an unavailable method as an ordinary
  build. A live submenu and an editor menu are different features (#2284).
* Pages 563–564 give two squad limits. A core definition can describe
  32 members while native build admission is constrained to 30.
  The independent Field Yard operation also has a 30-object limit.
* Pages 569–570 document loss of an active infestation countdown on
  legacy reload. Pages 559 and 593 similarly identify limitations around
  refit saves and custom campaign progression. Treat these as compatibility
  decisions requiring tests, with no implicit native data loss.

## Per-game references

Pages 4–148 cover content setup, assets, interface, technology, AI and
configuration. Compare [configuration](data/cfg.md), [AI](data/aip.md)
and [technology](data/techtree.md). Pages 149–367 cover the ODF hierarchy,
weapons, ordnance and configuration. Use [class inventory](data/odf_classes.md)
and the [per-game grades](data/README.md). Pages 368–488 cover mission
scripting, separate from campaign discovery. Pages 489–493 cover modding
practice. The extension reference and walkthrough are on pages 494–608.
Pages 609–610 identify source boundaries.

The appendix on pages 611–622 has 1,037 indexed references including
repeated names. Cross-checking against the data files yielded 113
extension entries, 630 other ODF or class-context matches, 270 RTS
configuration references and 24 general topics. The three final
ShieldSpecial fields share the [first field's record](data/odf/shieldspecial@.toml)
and are covered by #1956. Of the configuration references, 96 had name
matches and 174 need reconciliation with the header inventory and #2099.
The name comparison includes entries documented as ODF fields. It does
not establish which engine reads a header or which defaults are correct.
Commands such as `selectPodsTogether` and `breederConsumeRadius` appear
in the chapters outside the alphabetical index. A chapter-level review
is still required before calling any of these inventories exhaustive.

## Evidence to collect before promotion

* For the production rows, capture admission and cancellation on a real
  queue, the original owner's balance after a transfer, AI choices, the
  restored queue and peer digests. An object appearing on a button does
  not establish which producer will execute it.
* The KA2 AE 1.6 Linux comparison reproduced the four populated catalogue
  slots through direct and Roots mounts. All map and briefing references
  resolved and the artwork paths were present. Mission readiness still
  classified every populated entry as blocked on that install. Check
  drawing, launch, progression and return separately (#2277 and #2296).
* Content and replay checks covered the two GOG bases, Future Tense,
  Millennium Project, the Borg Incursion variants, Fleet Operations 4,
  Roots and KA2 AE 1.6 (#2306). Those checks did not establish original
  engine parity, long-run economy or Windows behaviour.

### Published source and local revision review

The published extension snapshot remains 7eaa2c7. Its 48 module directories
each have a source matrix row. The remaining directory, `refit_common`,
contains shared helpers. The upstream Rust census also tracks implementation
units in the core, renderer, media, mission runtime and host adapters. Its
receipts explicitly leave manual acceptance open. Its 151 migration units and
the guide's 92 behaviour rows count different things.
[Source census](https://github.com/TamsynnImogen/A2FOExtensions/blob/7eaa2c76d3a7cd287a8f36940ad62c273cfabb76/rust/expanded_migration_inventory.json)

The locally available 4ee2095 revision changes fire-arc startup when the
optional hover preview is unavailable. For rows 42 and 43, check firing
eligibility headlessly and preview rendering separately. STA64's simulation
already evaluates arcs without a renderer. Original-host preview comparison
remains open. Row 45 also has simulated saturation and restoration tests.
The same check on the extension host is outstanding. [Scalar interception](behaviour-changes/fix-2294-scalar-defence.md)

Rows 39 and 81 have active implementation and acceptance work in #2917 and
#2914. Quad shield art and desktop output selection each have a fallback with
its own observable result. Row 91 still requires an instance-specific shield
capacity edit to survive live simulation and a reopen. The map reader accepting
unequal pairs alone does not meet that requirement.
