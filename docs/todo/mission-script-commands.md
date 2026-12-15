# Mission command calls follow each game (#2028 C2)

## Follow-ups

- [ ] `Mine` with no target, `CommandAllShips(MINE)`, `giveOrder(Order.Mine)` (#2028 C2): the engine clears the freighter's node and leaves the choice to the freighter's own mining step (its closest safe resource); STA64 still names the nearest node at the call. Needs that choice measured and a sim order without a node.
- [ ] YELLOW_ALERT and GREEN_ALERT as commands (#2028 C2): the engine also drops the craft's current target; the sim's Armada II alert order does not.
- [ ] SPECIAL_WEAPON_AUTONOMY as a command (#2028 C2): the engine sets the level only when the game setup allows automatic special weapons, and with no network transport object skips it; whether that object exists in a campaign is not established. STA64 always sets it.
- [ ] Commands still raising in `CommandAllShips` and `SetCommandWhatWho*` (#2028 C2): GO and the other target-reading commands without a target, DECOMMISSION (the yard handling is unclear), COLONIZE (the command path has no special-forces gate, the script order does), FOLLOW, TRANSPORT and its variants, PATROL without a path, CANCEL_BUILD, rally points, REPAIR_OTHER, resource trading and recycling, WORMHOLE, formation commands, SPECIAL_ATTACK (#1353, #883); `SetCommandWhatWhoParamVO` with a parameter for GO, ATTACK and MINE; `SetCommandWhatWhoWhereVO` with anything but BUILD.
- [ ] `giveOrder(Order.Go, nil)` (#2028 C2): which MMM overload a Lua nil reaches is not established (the object form would dereference no object); still counted.
- [ ] Left with the AI and combat claims (#2028 C2, comments on #916, #883, #1353, #539): `EnableTeam`, `DisableTeam`, `EnableAllAITeams`, `DisableAllAITeams`, `SetIsAITeam` (the forced flag-back also turns the seat's wormhole travel back on), `SetTeamDistressCallRange`, `ResetStrategyCycle`, `TeamKamikaze`, `TeamAttackAll`, `SetTeamText`, and the remainder of `Special_Attack` (`IsCompromised` during a temporary takeover: done by mission/compromised-and-queue).
- [ ] Fleet membership on commands (#2028 C3): the Fleet Operations hooks make a craft leave its script fleet on some of these commands; batch C3.
