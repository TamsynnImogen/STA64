# Roots scripts: yards, docks and queues

## Follow-ups

- [ ] `BuildQueue:push` onto an evolver: the original takes the class, STA64 does nothing. Read what the evolver then does with a class its own build list lacks, and whether a construction rig's list ever starts one. (#2941)
- [ ] `buildFreighter()`'s freighter should queue at the station's berth. STA64's berth line is made of freighters with a hold to unload and of trade visits; an empty freighter without a job is neither. Read what the original's freighter does once it reaches the berth (idle there, or go mining) before giving it a place in the line. (#2941)
- [ ] A script's change of class data (`ProducerClass:setitem`, writes to `transferRates`) needs: a new edit (a protocol number), an override table in the simulation (saved, in the digest), and one place all readers of a class's build list and rates go through (orders, the build menu, the computer player, the tech tests), as they read the shared content today. (#2941)
- [ ] The queue limit a script's push meets is the producer's own; compare it with the original's fixed list length when a class sets a longer or shorter one. (#2941)
- [ ] A pushed item at the head of the queue starts like any unpaid job: it waits for officers, and where the game tests an unpaid head's technology again it is dropped when the test fails. Read what the original does with a script-pushed head that its owner could not have ordered. (#2941)
- [?] A Roots mission with a trader: the station's docking state reads Exit once and the next trader still waits until the first has flown clear.
