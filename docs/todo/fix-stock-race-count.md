# Stock race list count

## Needs your check

- [?] #1793 Compare a stock list without a count with the same list declaring one race. Repeat under each hook before changing implicit hook lists.

## Remaining

- [ ] A `race<i>` entry that is empty, unreadable or nameless must still make a default race in its slot (STA64 skips it), and the remaining race lookups (map objectives, playable race, `canTrade`) must compare the name exactly, case included.
