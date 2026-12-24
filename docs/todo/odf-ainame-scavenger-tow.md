# aiName: an unowned scavenger tows derelicts to its home (PR #2547)

## Needs your check

- [?] Roots: place an unowned scavenger on a map next to a derelict and check that it tows the derelict to its starting point, repairs there and stays; and that with no derelict it does not fly to the map edge (#2400).

## Follow-ups

- [x] The marauders STA64 sends in from the map edge carry their tow over the edge and leave; the original's arrive from an off-map point, take the derelict home there and stay, ready for another one, so they keep counting against the arrival limit. Until a derelict turns up STA64's wait in plain sight at the map's edge, the original's outside it. The sim can already do this: `Sim::off_map_pose` (`warp_in.rs`) is the original's pick of the point, a craft that comes into play outside the map is not confined to it, and homes are saved; so an arrival only has to start there and keep its home row (#2400). (done in `odf-ainame-offmap-home.md`'s PR)
- [ ] An owned craft with the salvage controller also looks for derelicts while idle and steals them when marauders may steal (after the craft's own idle step). No shipped data gives a seat such a craft; not modelled (#2400).
- [ ] A scavenger that changes owner and becomes unowned again takes its home where it became unowned; the original keeps the point where it came into play (#2400).
- [x] When the way home fails again after a retry, the original picks a new home off the map; STA64 keeps the old one. It needs one saved mark per scavenger; the point is `Sim::off_map_pose`'s (#2400). (done in `odf-ainame-offmap-home.md`'s PR)
- [x] The salvage controller's warning voice to the towed craft's owner is not played (#2400). (done in `odf-ainame-damaged-key.md`'s PR: `SimEvent::SalvageTowStarted`)
- [ ] A match that disallows Ferengi removes every craft with the salvage controller as it comes into play; STA64 has no such match option (#2400).
- [ ] The original's derelict search takes craft of a team whose setup flag is set; STA64 reads that as a seat's craft (inferred). The target's "nobody tows it" field and the target-disabling nebula (STA64: a nebula that hides its contents) are inferred readings too (#2400).
- [x] An unowned scavenger runs no craft update at all in the original (no idle fire, no attack state); whether STA64's neutral units ever fire on their own is not checked here (#2400). (checked: only seats have enemies in STA64, so a neutral unit picks no target)
- [ ] A derelict taken home is removed without a record; the original enters it in the match's debriefing as a stolen ship. STA64 has no stolen removal for the debriefing (#2400).
- [ ] The idle search runs on one match-wide timer; the original times each scavenger from when it came into play (#2400).
