# ShieldSpecial models for the special-weapon bubbles (PR #2413)

## Needs your check

- [?] Fleet Operations profiles: an empty or null `ShieldSpecial1` to `4` value, or one naming a missing model; STA64 treats an empty value as absent and draws the stock model. Bench checklist #1772.
- [?] Armada I: whether its remodulation draws a bubble, and with which model; STA64 draws none there until compared. Tracked in #1956.
- [?] Several clairvoyant links on one craft: the original starts one effect per link, STA64 draws one bubble. Tracked in #1956.

## Follow-ups

- [ ] Fleet Operations profiles: a craft a boarding party captures (not a starbase) gets the remodulation's timed invulnerability and its bubble for a few seconds, and a replace-vessel special carries a running remodulation over to the new vessel. The sim has neither yet; add them as sim rules, then the bubble follows from the view row. Tracked in #1956.
- [ ] Headless frame of the remodulation bubble on Roots content: a bench `special` order of the remodulation on an allied craft answered but raised no effect in a headless session, so no frame shows the bubble yet. Find why the order does not land there, then take the frame. Tracked in #1956.
