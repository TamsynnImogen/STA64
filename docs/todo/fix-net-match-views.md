# A network match shows the ships' system states (PR #2986)

## Needs your check

- [?] Network match, two machines: a ship with a damaged or switched-off system shows it on both machines as a local match does (system readouts and icons of the selected ship, weapon buttons, wireframe tint).

## Follow-ups

- [ ] The bench's link (`bench::Idle`, fed through `SimLink::feed_with_production_and_cargo`) gets the production and cargo lists only: node amounts, system states, weapon waits and speed limits stay empty, so bench frames show every system whole. Feed the remaining lists from the bench's sim.
- [ ] The path debug overlay and the movement plan trace answer nothing in a network match (`PeerSource`, written out since this PR). Decide whether the overlay should work there for the local seat's own ships.
