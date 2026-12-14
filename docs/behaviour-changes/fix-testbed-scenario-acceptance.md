# PR #2007: Require twelve victories and uninterrupted Sandbox play in Testbed smoke checks

Evidence grade: measured with synthetic failure fixtures and private Native Testbed staging. This affects QA tools only.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Scenario acceptance | Native Testbed | The driver could succeed after a failed process, loss or missing result | Require successful exit and a verified win for each scripted run. Require Sandbox to stay active for 18,000 ticks | Prevent false readiness reports |
| Mission playthrough example | All | Timeline only | Optional outcome checks use the actual outcome, errors and final tick. Normal timeline mode is unchanged | Distinguish an active game from a blocked or held ending |
