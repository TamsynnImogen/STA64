# Banked cannon shots and segmented override shots

- [ ] [all] `saveFire` / `maxShots` / `minimumShotInterval`: list the weapon classes built on the engine's cannon class (`cannonimp` among them or not); only `cannon` banks now. Needs a static reading.
- [ ] [all] `saveFire`: what counts as holding a target in the originals (an ordered target out of reach or arc?), and whether the bank survives losing it. STA64 counts only a target the weapon can pick and drops the bank. Needs a static reading.
- [ ] [all] `saveFire`: a weapon granted by an effect banks nothing, and the bank's interval is not carried to a replacement craft.
- [ ] [all] `segmentLength`, `segmentRadius`, `segmentTexture`, `segmentVariance`: not drawable from what is read. Open: which ordnance class label builds the target-override shot, what the chain runs between and for how long, what `segmentVariance` offsets by and how often it changes, whether the radius is a half or full width, how the sprite lies on a segment.
- [ ] [FO Roots] `missLifeTime`: its consumer is not traced.
