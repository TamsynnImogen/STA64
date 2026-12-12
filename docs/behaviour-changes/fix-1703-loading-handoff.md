# PR #1828: Keep the stock camera across loading metadata updates

Evidence grade: measured in STA64 CI on Windows and macOS. Scheduling cause read from STA64.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Stock loading handoff | Fo3, FleetOps4, Fo4 with a stock screen | Starting a match could replace the stock camera on the next frame. | Match data arrives before the screen checks for changes. A late briefing title leaves the stock screen in place through its hold. | Only the briefing needs the updated title. |
