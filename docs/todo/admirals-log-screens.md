# Admiral's Log individual screens (LOG-B, #1748, PR #1862)

## Needs your check

- [?] Admiral's Log, classic looks: compare the Ships, Build, Battles and Tally screens with the original in stock Armada II, Fleet Operations 3.x and 4.0 and Roots (filters, entry stacking, picture placement, overlays, scroll bar behaviour); bench checklist #2946.

## Follow-ups

- [x] Admiral's Log: draw the overlay pictures after the lists, unstretched, anchored at their rectangle's top-left and cut to it. (fix: The two overlay pictures of each direction are drawn last, over the lists, each at its rectangle's top-left corner at the picture's own size and cut to the rectangle (never stretched), merged with the selected player's colour; read from the executable, static) (done in odf-roots-button-colours-tables)
- [ ] Admiral's Log Build screen: what the date column shows is not read; STA64 shows when the class was first built.
- [ ] Admiral's Log: the Battles cells' texts and the Tally effectiveness formula, wording and kills/destroyed columns are still STA64's own, the string-table keys of the battle results and the effectiveness lines included (what counts as one battle is done in fix-admirals-log-counts).
- [x] Admiral's Log (bench): give a craft an unknown `shipClass` word (and once a craft whose parent ODF sets a class) and see under which Ships filter it appears. (settled: An unknown `shipClass` word leaves the class field unwritten in the engine (the craft class constructor writes it only on a match); a starbase is always a station; STA64 keeps its smallest-craft default for an unknown word as its own choice, noted in the key file; no bench needed; read from the executable, static)
- [x] Admiral's Log: the Ships record cap drops the oldest ended ship first, but can grow past the cap while every recorded ship is still alive. (accepted: Ships record cap edge case with all ships alive; nobody plausibly hits)
- [x] Admiral's Log code: the classic individual-screen helpers (`ships`, `battles`, `build`, `scrollbar`, `cell`) pass the same eight values each and carry `#[allow(clippy::too_many_arguments)]`; a small per-screen context struct would drop the allows. (accepted: Clippy allow cleanup nit in individual.rs; test-free cleanup)
