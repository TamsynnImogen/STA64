# PR #2323: Simulation: resolve owner-specific vessel classes on capture

Evidence grade: read from the A2FOExtensions ownership guide and verified on synthetic mounted definitions. No original-engine measurement.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| factionTextureSuffix and implicit Borg suffix | A2, FO3, FleetOps4, Roots | appearance only | map and race starts plus permanent handovers can select a matching same-kind ODF | use the owner's vessel definition |
| recapture | same profiles | no class handoff | use canonical base when no matching class exists | avoid stacking suffixes or retaining a former owner's variant |
| conversion state | same profiles | owner edit kept the same class | ordinary replacement preserves fractions, crew up to cap, motion and damage | avoid healing the prize |
