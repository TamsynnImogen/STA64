# Admiral's Log individual screens (LOG-B, #1748, PR #1862)

## Needs your check

- [?] Admiral's Log, classic looks: compare the Ships, Build, Battles and Tally screens with the original in stock Armada II, Fleet Operations 3.x and 4.0 and Roots (filters, entry stacking, picture placement, overlays, scroll bar behaviour); bench checklist #1772.

## Follow-ups

- [ ] Admiral's Log: which side of the frame art the two overlay pictures lie on and whether they stretch to their rectangle (drawn under the lists, stretched; not established).
- [ ] Admiral's Log: the header, filter and entry texts of the four screens are STA64's own words; the install's string-table keys for them are not traced (only the race label keys and the default label keys are read).
- [ ] Admiral's Log: the Build sort directions, whether a second click reverses them, and what the date column shows (first-built time in minutes and seconds for now).
- [ ] Admiral's Log: what the engine counts as one battle (STA64 groups losses within 20 seconds), the Battles columns' cell texts, the Tally effectiveness formula and wording, and the Tally kills and destroyed columns.
- [ ] Admiral's Log: the scroll slider's placement and dragging, mouse-wheel scrolling and the scroll step (a line per arrow press, a window per click beside the slider) are not established.
- [ ] Admiral's Log: nebula, trade and spending events of a ship are not recorded, so the Ships entries lack those lines.
- [ ] Admiral's Log: an unknown `shipClass` word keeps the previous value in the engine; STA64 uses the default, because ODF layering of the word is not traced.
- [ ] Admiral's Log: the Fleet Operations hook's picture search for ship pictures is the `.png`-first rule only.
- [ ] Admiral's Log: a ship that changes owner (captured, given away) stays on its first owner's Ships list as present; the engine's own rule for that (its team-change record) is not traced.
- [ ] Admiral's Log: a ship destroyed while its decommission order runs is shown as recycled, not destroyed; whether the engine records it so is not established.
- [ ] Admiral's Log: Tally rows that would run past `bottomY` are left out (no scroll bar); the engine's clip of the Tally rows is not traced. An overlay rectangle with no size draws the picture at its own size (not established either).
- [x] Admiral's Log: the Ships record cap drops the oldest ended ship first, but can grow past the cap while every recorded ship is still alive. (accepted: Ships record cap edge case with all ships alive; nobody plausibly hits)
- [x] Admiral's Log code: the classic individual-screen helpers (`ships`, `battles`, `build`, `scrollbar`, `cell`) pass the same eight values each and carry `#[allow(clippy::too_many_arguments)]`; a small per-screen context struct would drop the allows. (accepted: Clippy allow cleanup nit in individual.rs; test-free cleanup)
