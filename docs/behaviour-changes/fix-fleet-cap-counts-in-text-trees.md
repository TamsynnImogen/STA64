# PR #2851: A build in progress fills a fleet cap in the build menu and for AI players

| key / rule | profiles | before (STA64) | after | why |
| --- | --- | --- | --- | --- |
| `fleetCapFile` with builds in progress, under a text (`.tt`) tech tree | Fo3, Native | the sim refused the build at the cap, but the build menu still offered it and AI players kept ordering it; a slot whose `buildItem#Availability` asks for a full cap or for room (16, 32) did not see the builds in progress | while the builds in progress fill the cap the button is locked and AI players do not order it; a slot with 32 is hidden and one with 16 appears | the hook's cap check, which the availability flags use too, takes the builds in progress from the cap file's `countConstructions` and asks nothing of the tech tree (read from the executable, static; not measured in the running game) |
