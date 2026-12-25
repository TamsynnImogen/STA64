# PR #2768: Freighters unload when a station stands on their place in the dock line

Evidence: STA64's own rule. In the original games ships slide over stations and reach such a spot (read from the executable, static).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| a dock entry or a place in the dock line that another station covers | all with a guided dock or a dock line | the freighter never arrives and never unloads | touching the covering station counts as arrived; the freighter waits its turn there and unloads | ships of the original slide over stations and reach such a spot; STA64's own rule |
