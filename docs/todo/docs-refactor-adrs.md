# Refactor ADRs 0016 and 0017 accepted, with their work packages (PR #2637)

## Follow-ups

- [ ] Stock Armada II, repair at an ally's yard: the pointer and the HUD (`repair_yard_for` in `crates/sta_sim/src/context.rs`) offer a team-mate's yard, the simulation (`repair_yard_ok` in `crates/sta_sim/src/repair/service.rs`) takes own yards only. Read in our code, not tried in play. Check it, then fix it in a PR of its own, before or after SIM-84.
