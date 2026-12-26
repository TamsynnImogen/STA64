# Follow-ups of the systems a class does not have (fix/absent-systems-read-as-off)

- [ ] Armada II family: a system the class does not have reads as online on a unit under construction, also when a script disabled it, because the view's `absent_off` leaves unfinished units out (`sta_sim` `appearance.rs`). Not read: what the original answers for one.
- [ ] A click on a repair yard (`needs_visible_repairs`, `sta_sim` `context.rs`) still differs from what the sim takes. Offered and then dropped: an otherwise whole ship under a timed effect that takes its shields down (every game but stock Armada II), and a team mate's yard in stock Armada II (`repair/rules.rs`). Not offered though the sim takes the ship: one whose engines a timed effect holds.
- [ ] Not read: what a click on a repair yard does in Armada I.
