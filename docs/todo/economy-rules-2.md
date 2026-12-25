# Freighter and mining rules in one place (SIM-88, second part)

## Follow-ups

- [ ] The Armada II family's dilithium store has no maximum in STA64 (`dilithium_store_is_limited` in `crates/sta_sim/src/economy/rules.rs`): the answer from before the rules file, a known gap. W-096 (a store maximum for every resource and game) replaces the rule and Armada I's cap with it.
- [ ] Armada I, not read: how a freighter chooses its node, what it remembers when idle and empty, and what a Mine order on a ship does (`FreighterWork::SetByOrder` in `economy/rules.rs` is STA64's own rule there).
