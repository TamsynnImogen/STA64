# Sweep slice M2, small UI and voice keys (#2001)

## Needs your check

- [?] `isTranswarpGate` (#1772): in stock Armada II with a transwarp gate open at a sensor array marked as a gate, right-click the array with ships selected: they should fly into the gate and come out at its far end, with the wormhole cursor over the array; also with an enemy's array.
- [?] `insufficientOfficersEvent` (#1772): in stock Armada II, Fleet Operations 3.x and Roots, queue a ship with too few free officers and enough dilithium: the race's line repeats while it waits. Bench: how often it repeats against the original (STA64 says it each tick the head waits, spaced by the event's `TriggerInterval`).
- [?] `hullTooltip` (#1772): Evolution or Roots, a unit whose class sets it: which tooltip of the single selection display shows the text (STA64: the hull picture's, instead of the unit's name).

## Follow-ups

- [ ] `insufficientOfficersEvent`: a build waiting for dilithium says the dilithium advisor line in the original; STA64 says nothing for it yet. The other resources (crew, latinum, metal, biomatter) are tested after the officers and have their own lines too. (build-ready: Armada II, Fleet Operations 3.x, 4.0 and Roots: rule as stated)
- [ ] `insufficientOfficersEvent`: the Fleet Operations 4 hooks play it from a second refusal site, not traced; Armada I's fixed officer shortage line is not played; a construction rig that cannot start for officers drops its build without a line (the original's rig start path is not compared).
- [ ] `eventRepairTargetStation`: STA64's repair ships do not beam stations (SIM-41's first slice takes ships only), so the order is said but not carried out; the right-click vote does not offer a station either.
- [ ] `isTranswarpGate`: the original also takes the gate action under the armed Move pick; STA64 applies it to the plain right-click only.
- [ ] `percentNebulaWarn`, Roots: a builder whose class sets exactly 0 still draws one element of its build display at a full queue (which element is a bench question), and the one fixed sentinel value makes a built or destroyed craft add or remove its class's `maxExtraWeapons` to its team's officer limit (whether the product's or the producer's class counts at the build is not traced). Neither is applied; no shipped data uses the sentinel.
- [ ] `keymapLabel`, Armada I: read `keymapLabel` into the unit definition, bind the build hotkey actions from the install's `Input.map` (each action's label is its own action name, kept as code constants), and on a press queue the first build-list class whose `keymapLabel` matches exactly, when its build button is enabled. (fix: The table is settled: every Armada I build hotkey action carries, as its fixed label, exactly its own `Input.map` action name. On a press, the selected builder (not busy) searches its build list for the first class whose `keymapLabel` equals that name (exact, case-sensitive) and queues it if that class's build button is present and enabled. STA64 does not read `Input.map` or `keymapLabel`; read from the executable, static)
