# PR #2380: Audio: use authored Fleet Operations phaser and photon hit sounds

Evidence grade: read from data, original playback not measured.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Ordinary phaser and photon `hitSound` | FO 3, FO 4, Roots | Generic hit even with an authored ordnance cue | Use the inherited cue when the impact explosion has no sound. Defer a beam explosion to its draw event. | Guide p. 276 and alpha feedback. Static evidence for special weapons alone leaves other ordinary classes unverified. |
