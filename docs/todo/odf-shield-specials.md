# ShieldSpecial models for the special-weapon bubbles (PR #2413)

## Needs your check

- [?] Armada I: whether its remodulation draws a bubble, and with which model; STA64 draws none there until compared. Tracked in #1956.

## Follow-ups

- [x] Fleet Operations profiles: a craft a boarding party captures (not a starbase) gets the remodulation's timed invulnerability and its bubble for a few seconds, and a replace-vessel special carries a running remodulation over to the new vessel. The sim has neither yet; add them as sim rules, then the bubble follows from the view row. Tracked in #1956.
- [ ] Headless frame of the remodulation bubble on Roots content: a bench `special` order of the remodulation on an allied craft answered but raised no effect in a headless session, so no frame shows the bubble yet. The control channel's answer only means the order was queued. The likely cause is the tech gate: under the Roots tech tree the remodulation needs its research item, which a two-craft scene does not have, so the cast is refused (review of #2413, static). Take the frame with the research item in the scene or under a full tech tree. Tracked in #1956.
