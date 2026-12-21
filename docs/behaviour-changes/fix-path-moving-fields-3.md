# PR #2390: Pathfinding: judge moving fields at the speed actually flown

Evidence grade: STA64's own steering rule, not measured (two playtest recordings, 2026-12-21). That Armada I cruises at its warp speed where the order allows warp and the course end is at least `tooCloseForWarp` away is read from the executable, static (the flight model's existing rule).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Speed a moving-field judgement assumes | Armada I | The impulse speed (under the caps), though the craft cruises at warp | Its warp speed where its order allows warp and its course end is far enough, under a nebula's warp cap; the impulse speed otherwise | Warp ships judged at a fifth of their speed turned back for fields they outran |
| Field behind the craft | All | Counted when it met the course at the speed judged | Not counted when it is behind the craft, moves along its course slower than the craft flies now and passes clear of the craft's body | Ships turned round for fields they were leaving behind |
| Craft slower now than the speed judged | All | Judged straight on as if already at that speed | Also judged getting up to speed late (up to a second from rest), a field crossing its line meanwhile counting | A craft at rest, judged at warp, counted a field as gone that ran into it while it sped up |
| Way past a moving field that leads back | All | Taken when it was the only or quickest way, so a ship turned back down its own track | Never taken as a way past; only as an escape where a field is about to run over a craft that cannot stand, otherwise it brakes | Ships looped back to pass fields |
| Fields a way round goes round | All | Every field near the course | Only those met straight on and those a way round them crosses, so a way never wraps a belt's tail it does not cross | Aims stretched round whole belts |
