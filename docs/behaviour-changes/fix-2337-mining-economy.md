# PR #2416: AI: supply a working freight receiver for unlocked Armada I miners

Evidence grade: installed mod data, synthetic simulation and installed STA64 matches. No original game opening comparison.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Skirmish fallback with no build rows | Sta1Classic | Only built a refinery to unlock a miner or satisfy another production objective | With a finished dilithium miner and resource sites, deploy one affordable, buildable receiver before yard spending if none is present or pending | A freighter can be available without a drop-off. Classic starbases cannot take freight. Guide pp. 83–85 and 92–96 cover prerequisites and plans, p. 203 describes the transfer interface. The fallback is native policy. |

The Fleet Ops guide lists zero as the transfer default for MiningStation. Classic uses its existing resolved rate, including the Armada I default of 100 for an omitted key. Explicit zero stays unavailable. No ODF default changes here.

See #2337 and the regression classic_empty_aip_supplies_one_working_receiver_for_unlocked_miners. Both Future Tense mounts delivered 32 times in 27,000 ticks on 2blue at 62ecb7870. This can delay the first armed build in exchange for sustained production.
