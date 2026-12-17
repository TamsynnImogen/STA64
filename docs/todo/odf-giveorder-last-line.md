# Separation special: fusion cancel (found while closing the Mine order follow-up)

## Follow-ups

- [ ] Separation fusion: the engine plays a cancel event and refunds the fusion's metal cost once paid when a fusion is cancelled; STA64 does neither (read from the executable, static).
- [ ] Separation fusion, stop on a half: in the engine a stop does not cancel a fusion (read from the executable, static). STA64's stop clears the half's travel goal without removing the fusion, which then ends at its duration or at the next step that sees a half's goal changed; whether the engine's fusion keeps driving the halves after a stop was not read.
- [ ] Separation fusion, a new order on a half: the engine cancels the fusion at once for both halves when one of them takes an attack without a target after the fusion special (read from the executable, static); STA64 keeps the record until its duration ends, the halves never meet and nothing is replaced (test `an_integration_that_switches_to_attack_takes_the_attack_and_the_fusion_lapses_without_replacement`). Stock data sets `switchToAttack` off, so only a mod meets it.
