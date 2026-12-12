# PR #1849: Race defaults and Armada I key boundaries

Evidence grade: static loader and key reads (#1793), with the compatibility extension checked separately. No original runtime comparison.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Race interface files | Armada II family | Missing keys left paths empty. | Supply each absent path independently. | The loader has fallback paths. |
| Crew accumulation | Armada II family | An absent rate gave no income. | Default to three per second, preserving authored zero. | The loader supplies the rate. |
| Slots, caption, mode gates, officer multiplier and music | Sta1Classic | Later keys could override classic settings. | Use declared interfaces, display name and numbered tracks. Ignore later seat restrictions and multipliers. | Stock Armada I lacks these readers. Compatibility mods retain their extension rules. |
| Multiplayer music | Armada II family | A missing multiplayer file selected the mission track. | Use the multiplayer key alone and retain profile-specific numbered tracks. | The original multiplayer reader has no mission-file fallback. |
