# aiName: a mission script's switch of a seat's AI team flag reaches the computer-seat idle rules (PR #2549)

## Needs your check

- [?] Roots: in a mission whose script sets the human's team to an AI team, check that the human's back-to-work freighters stop going back to mining on their own and that its idle craft at red alert chase what they scan.

## Follow-ups

- [ ] Armada I keeps the setup's seats for its computer-seat rules (engagement, derelict picks); whether Armada I's `SetIsAITeam` writes a flag those rules read is not read.
- [ ] `SetIsAITeam(computer seat, false)` has no lasting effect here; in the original the flag is false until that seat's next AI step, so craft updated in between may see it. The update order within a tick is not read.
