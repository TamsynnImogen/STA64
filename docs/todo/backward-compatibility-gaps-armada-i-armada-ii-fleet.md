# Backward compatibility gaps (Armada I, Armada II, Fleet Operations)

What the original games read or do that STA64 does not yet, so original
content and mods keep working. Compared on 2026-11-16 against `main` at
`37283fe8`.

Source tags, on every line:

- `[A1]` Armada I only.
- `[A2]` Armada II only (new in Armada II).
- `[A1 A2]` both stock games.
- `[FO]` Fleet Operations addition (its hook library).

Fleet Operations runs on the Armada II executable, so every `[A2]` and
`[A1 A2]` line also applies to Fleet Operations content.

How to read it:

- Evidence grade for the key and name lists: read from the executable, static,
  not measured. Usage counts behind the ordering are read from data (`docs/data/`).
- A name counts as covered when it is a string literal in `crates/**/*.rs` (the
  rule `tools/data_inventory.py` uses). That shows the name is mentioned, not
  that the behaviour matches. Names read through a generic loader (`cfg_h.rs`,
  `gui_cfg.rs`) show as missing even where a mod's value would be picked up.
- "Not named" for a file means its name does not occur in the source; a file
  reached through a pattern or another file's reference can still load. Those
  lines are things to verify.
- Nothing here was run in game. Each item needs a WORKPLAN row and a claim
  before code; `[plan X]` marks a row that exists whose keys are not in code yet.
