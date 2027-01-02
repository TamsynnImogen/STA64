# Separation special: fusion cancel (found while closing the Mine order follow-up)

## Follow-ups

- [x] Separation fusion, stop on a half: in the engine a stop does not cancel a fusion (read from the executable, static). STA64's stop clears the half's travel goal without removing the fusion, which then ends at its duration or at the next step that sees a half's goal changed; whether the engine's fusion keeps driving the halves after a stop was not read. (done: `fix/fusing-formation`)
- [x] Separation fusion, a new order on a half: the engine cancels the fusion at once for both halves when one of them takes an attack without a target after the fusion special (read from the executable, static); STA64 keeps the record until its duration ends, the halves never meet and nothing is replaced (test `an_attack_ordered_during_a_fusion_lets_it_lapse_without_replacement`). The fusion special itself gives no such order, whatever its `switchToAttack`. (done: `fix/fusing-formation`)
