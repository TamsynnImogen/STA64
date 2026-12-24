# Bench batch 5: shields, cloak, nebula, point defence and collisionRadius (#1772, #883, #1739, #1775, #1765)

## Follow-ups

- [ ] Armada I cloak and health pool (#1739): STA64 holds the pool at zero from the engage to the end of the decloak; the bench measured the full cloak and its end only (immediate cloak), the engage and decloak halves are read from the executable, static. Measure the engage and the decloak halves.
- [x] Shields under the stock cloak in the Armada II family (#1739): stock Armada II drops them from the engage and returns them in one step a short fixed wait plus `shieldDelay` after the decloak (measured); Fleet Operations and Roots run the same routine (derived), Roots only with a nonzero `unsafeCloakDistance`. STA64 keeps stock-device shields up in every Armada II family profile. (done: `nebula/shields.rs` `a2_cloak_shields`, odf/roots-system-keys)
- [?] Point defence under a cloak (#1739): STA64 lets it fire past the cloak's hold in every cloak state in the whole Armada II family (Sta2Classic, Fo3, FleetOps4, Fo4; INTERIM since #2131); only the full cloak is measured (on Roots). Bench the engage and disengage halves in Roots, every state in stock Armada II, FO 3.x and FO 4, and whether a destroyed or script-switched-off weapons system or a derelict keeps it silent under the cloak.
- [ ] Point defence under a cloak in stock Armada II, Fo3 and FleetOps4 (#1772): not compared on the bench; STA64 holds it with the other weapons there. The static reading was wrong for Roots, so compare these too.
- [ ] Hits on a cloaked Armada I craft (#1772): STA64 lands them at an empty pool, so they cost crew; not measured.
- [?] Roots script weapons switch during a full cloak (#1772): does a script's weapons switch-on during a full cloak let the craft fire before it decloaks, and does a switch-off during the cloak keep the weapons off after it? STA64 (interim, derived from the shared flag): the switch-on keeps them held until the cloak ends, the switch-off keeps them off after it.
- [ ] A script's weapons switch-off during a cloak in Sta2Classic, Fo3 and FleetOps4: STA64 lifts it when the cloak ends (Armada I and Roots keep it off); not compared.
- [ ] Armada I selection radius (#1765): where Armada I takes it from is not traced (`collisionRadius` is out either way).
