# PR #2411: Audio: follow accepted menu mounts and play configured loading music

Evidence grade: guide, installed data and automated client tests. Original playback comparison pending.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Menu music and sound lookup on mod change | All front-end profiles | Sound remounted on a request. Streams and failed lookups could survive a switch. | Follow the committed VFS. Restart menu selection once on replacement, including same-name clips. | #2372 and #2377. Failed requests must keep the previous bank. |
| `cfgSOUND_LOADING_MUSIC` | FO 3, FO 4, Roots | Menu playlist continued through loading. | Use the nonempty mounted loading cue while loading. Keep existing fallbacks when unset. | Guide p. 113 defines separate shell and loading cues. |
