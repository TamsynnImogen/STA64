# ignoreTechtree follows the computer player's current AI plan (PR #NNNN)

- [ ] Computer player builds (Armada II family): the sim's AI build test (`allows_ai_build` from `crates/sta_sim/src/tech.rs`) still reads the seat race's Instant Action plan for `checkTechnologyAvailable`; it could read the plan value the computer player now reports (`CommandKind::PlanSkipsTech`, Fleet Operations 4.0 only so far) once the other profiles send it too.
- [ ] Fleet Operations 4.0: the plan value reaches the sim with the computer player's commands, so a plan loaded on one tick counts from the next tick on (the engine reads the team's plan at once); a replacement fired on the very tick of a plan change, or before the seat's first think, sees the value before it.
