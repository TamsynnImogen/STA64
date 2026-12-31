# Prices and recycling refunds follow the cost options

## Follow-ups

- [x] Fleet Operations 3 recycling by fractions: its hook always pays the four `recycle<Resource>` amounts times the cost factor and has no fractions, so a unit that sets none (nor inherits any) returns only its crew (read from the hook, static). Done in this PR: STA64 pays the amounts alone there; the fraction keys stay read for the yard choice.
- [ ] The Admiral's Log counts a started build as spending its listed cost (`admirals_log/report.rs`, already interim), not the price the seat paid. Read what the original's debriefing adds, then follow it.
