# aiName: a mission script's switch of a seat's AI team flag reaches the computer-seat idle rules (PR #2549)

## Follow-ups

- [ ] Armada I keeps the setup's seats for its computer-seat rules (engagement, derelict picks); whether Armada I's `SetIsAITeam` writes a flag those rules read is not read.
- [ ] The holding beam's automatic cast (FO 4 and Roots, `specials/automatic/utility.rs`) asks `computer_seat` too, so it follows the script flag now; whether the hook's team test reads the AI team flag is not read.
- [x] Armada II family: the target choice and the test for a valid target read the AI team flag, not the seat of the set-up, so a script's switch reaches them (read from the executable, static). STA64 asks the seat (`combat/targeting.rs`). The yard's research was not found among the readers of the flag. (done: branch `fix/weapon-targets`: the stock computer player's case beside and after an ordered special, `orders/a1_special_attack.rs`, asks the flag; the derelict test in `combat/targeting.rs` tells a computer from a human in Armada I only, so it keeps the set-up's seats)
- [x] Module docs in `crates/sta_mission/src/api/ai_switch.rs` and `crates/sta_ai/src/mission.rs` still say setting a human seat to AI "would hand the player's units to the AI"; reword to the sim side (the idle rules follow the flag, no AI runs for that seat). (review of #2549) Done in sweep/2026-12-24-leftovers: reworded.
- [x] `Sim::edit_ai_team` with `lobby` and `ai` both set on a seat no script made human stores a row equal to the default, which makes the digest section non-empty; skip storing default rows. (review of #2549) Done in sweep/2026-12-24-leftovers: a row equal to the setup's state is not stored.
