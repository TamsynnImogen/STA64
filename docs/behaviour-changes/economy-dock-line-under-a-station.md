# PR #2768: Freighters unload when a station stands on their place in the dock line

Evidence: STA64's own rule. In the Armada II family ships slide over stations and reach such a spot (read from the executable, static); Armada I is not measured.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| a dock entry or a place in the dock line that another station covers | all with a guided dock or a dock line | the freighter never arrives and never unloads | stopping at the covering station, on whichever side, counts as arrived; the freighter waits its turn there and unloads | ships go round stations in STA64, so nobody could reach such a spot; STA64's own rule |
