# Pace of animated lights and sprites

## Needs your check

- [?] Armada I: the blinking lights of a ship stand still in a pause and go faster at a higher game speed.
- [?] Armada II and Roots: muzzle flares, transporter glows and the glow of a wormhole can play at another pace than before, as they share an animation with a weapon's shot; compare one of each with the original.

## Follow-ups

- [ ] [A1] What a `spriteDuration` of zero or below shows: the original sets that length and divides by it without a check (read from the executable, static); STA64 holds the first picture (`render/sprites/pace.rs`, `anim.duration-override`).
- [ ] Which weapons set a light's pace is found again from the living units and the seats' preload lists after a load or a late join; classes that only destroyed units had drop out, so a light can change pace (`render/sprites/pace.rs`).
- [ ] Explosions and particles count their age on the steps of the match, which go on while a mission script has the world paused; the lights and shots stand then. Check whether the originals hold them too (`render/fx/stock_explosions.rs`, `render/particles.rs`).
