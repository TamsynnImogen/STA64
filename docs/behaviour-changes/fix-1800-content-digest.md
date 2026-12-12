# PR #1829: Compare formation and targeting rules in the content digest

Evidence grade: read from STA64 simulation consumers. Legacy key support follows the per-key grades.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `shipType` and `ignoreValidAsTarget` | Profiles that resolve these keys | Different formation letters or target overrides could compare equal. | Current digests compare the effective first letter on the unit and the enabled override on the weapon. | A different slot assignment or eligible target can change simulation results. |
