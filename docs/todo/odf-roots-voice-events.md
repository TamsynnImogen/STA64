# Unit voice events per game (PR #2325)

## Follow-ups

- [ ] Shift press of a special button whose craft all have it on: the original still gives an order with the activate flag (toggle stays on, attack line; an aimed weapon is fired again); STA64 gives no order and says nothing. The interim comment "no Shift variant" in `special_voice` is out of date.
- [ ] `insufficientOfficersEvent` and the shortage lines: the hooks compare the dilithium cost times the team's cost modifier against the stock plus one half, and only for races that use dilithium; STA64's refusal test compares the scaled cost against the stock.
