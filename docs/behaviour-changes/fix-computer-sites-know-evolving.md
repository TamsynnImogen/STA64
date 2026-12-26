# PR #2853: Computer players leave a craft that is turning into a station at it

Evidence grade: not measured. The placement check is unchanged; the computer player now knows what it knows.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Orders to an own craft that is turning into a station | all original games | The computer took the craft for idle and ordered another station from it at every plan; the game refused each order. The coming station did not count, so a second craft could be sent to build the same | The craft gets no further order until the station stands, and the coming station counts | A construction ship at work was already left alone; the craft carries no such mark |
| Building site beside a craft that is turning into a station | all original games | The search did not know the room of the coming station, chose a place there and was refused | The next free place, clear of the coming station | One rule for the search and the placement check |
