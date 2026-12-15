# Stock race list count

## Needs your check

- [?] #1793 Compare a stock list without a count with the same list declaring one race. Repeat under each hook before changing implicit hook lists.

## Remaining

- [ ] Race list (stock Armada II): keep an empty or unreadable `race<i>` entry in its slot (a race with defaults) instead of skipping it, and compare race names exactly (case-sensitive) where the engine looks a race up by name. Still open: how the Fleet Operations hooks (which replace race construction) load the list, and the name compare of every other consumer. (fix: In stock Armada II every `race<i>` entry within the count builds a race in slot i, in order, and gets the next race number; an empty or unreadable entry still takes its slot (a race with all defaults), so following slots and numbers do not move. Looking a race up by name (the ODF `race` key, scripts) is an exact, case-sensitive compare against the race ODF's `name`, first match wins; read from the executable, static)
