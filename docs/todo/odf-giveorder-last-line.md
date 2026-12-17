# Mine orders: the follow-up attack counts specials as weapons (odf/giveorder-last-line)

## Follow-ups

- [ ] The separation special's fusion cancel: the engine plays a cancel event and refunds the fusion's metal cost once paid when a fusion is cancelled; STA64 does neither (read from the executable, static).
- [ ] A stop on a fusing half: in the engine a stop does not cancel a fusion (read from the executable, static). STA64's stop clears the half's travel goal without removing the fusion, which then ends at its duration or at the next step that sees a half's goal changed; whether the engine's fusion keeps driving the halves after a stop was not read.
