# Cloak presentation (#1739)

## Needs your check

- [?] Cloak voice, sound and alert in a running game of each profile (the Armada I opacity); bench checklist #1772.

## Follow-ups

- [x] Cloak look: the ripple while engaging and disengaging and the Fleet Operations cloak's ripple while fully cloaked are drawn on main (`render/fx/stock_cloak.rs`); what remains is tracked by two other lines: the stock device's cloaked texture material (`odf-render-rumble-cloak.md` cloaked material bench question) and the enhanced-cloak light (`odf-render-rumble-cloak.md` enhanced-cloak light item). Close this line. (checked: no per-game rule needed: done on main except the two parts tracked elsewhere. A2, FO 3.x, FO 4: engine ripple, Fleet Operations cloak keeps it while cloaked; Roots: patched ripple and higher cloaked opacity (executable, static; done). A1: no ripple (executable, static; done))
- [ ] Armada I: during a cloak transition the hull should show the transition material's texture instead of its own; not drawn (see also `odf-render-rumble-cloak.md`, the cloak ripple).
- [x] Roots `stepSize` zero: map objects, script spawns and starting units now engage too (fix/roots-spawn-cloak-fire). The research gate and the Fleet Operations cloak continue in `docs/todo/fix-roots-spawn-cloak-fire.md`.
- [ ] Cloak voices, Armada I (bench): with an allied computer player in a skirmish, watch an allied craft cloak and listen for its engage line; STA64 keeps it silent as in Armada II. (settled: Armada II family: a captain's voice line, cloak lines included, is said only for craft of the local player's team; allied craft stay silent (the Fleet Operations and Roots hooks pick a variant line and then use the same check). STA64 does the same. Armada I is not traced; read from the executable, static)
- [x] Cloak events: `Specials::started` is said "never carried over a tick boundary", but the Roots spawn engage (`cloak_built_units`, after the specials step) is flushed by the next tick's step; a snapshot in between drops that voice and sound (presentation only, not hashed). Fix the comment or flush at the end of production. (accepted: Comment inaccuracy in specials/mod.rs about tick boundary; cleanup nit)
- [x] `eventCloakDisengage` key note lists "a hit" among the causes "in every game": decloaking on a hit is the `decloakOnHit` key's rule, not one of the originals'; say so in the note. (accepted: Key note wording about decloak on hit; docs nit)
- [ ] Cloak sound for an enemy craft: its decloak's `offSound` needs the craft in the client's seen set, which a fully cloaked enemy is not, so it is likely silent; whether the originals play it for an unseen craft is not established (bench #1772).
- [x] Replay format 35 note in `replay.rs` says neither rule "moves the content digest", but the typed `cloak_when_built` is digested when set, so Roots content with a zero `stepSize` stock device now digests differently; reword the paragraph (format 34 is refused either way). (accepted: Comment in replay.rs still says none moves the content digest (replay.rs:108); comment nit)
