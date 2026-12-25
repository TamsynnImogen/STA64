# Sight: an object with `clearsFog = 0` is hidden from its owner in the fog (#2690)

## Follow-ups

- [ ] Armada II family: an enemy selected alone is deselected when it goes out of the player's sight (read from the executable, static; Armada I not read). STA64 keeps it selected; only own objects follow the rule (`sim_link.rs`, `drop_unselectable_from_selection`) (#2690).
