# PR #2351: Point defence: gate interceptions on scalar shotDelay in extension content

Evidence grade: guide pp. 543–544 and A2FOPointDefenseCycles 7eaa2c7, synthetic Linux saturation and toggle tests. Reference-engine comparison pending.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| shotDelay alone for extension point defence | A2, FO3, FO4 and Roots with A2FOPointDefenseCycles selected | ordinary per-profile timing even with the extension | apply the inherited delay before another shot | prevent an unintended burst through the stock search loop |
