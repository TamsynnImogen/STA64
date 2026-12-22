# PR #2504: HUD: damaged-ship cycle per profile

Evidence grade: read from the executable, static (the Roots patched routine; the stock routine in
the others).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| select-next-ship key | FO4 Evolution | the Roots damaged-ship cycle | the stock cycle: own ships in id order, passing over a ship without a controller | the executable is the stock one and its hook leaves the call alone |
| damaged: hull | Roots | hull below its maximum | hull at or below 90 % | the patched routine's test |
| damaged: crew | Roots | not tested | crew at or below 70 % | the patched routine's test |
| damaged: gravity-mine slow | Roots | not tested | a slowed craft counts as damaged | the patched routine's test |
| candidates | Roots | armed ships only | any own living visible ship on screen except miners and producers (ships and on-screen are interim filters, to be measured) | the patched routine excludes by miner and producer, not by weapons |
