# ODF keys no target game reads (string check)

## Follow-ups

- [x] `constructionChunks`: no target game reads it, but STA64 applies a built-in default chunk count to the construction effect of every unit in every profile and look (not gated) that does not set it; decide whether stock profiles keep that default or the effect follows the original (#1763). Done: the face-limit reveal unless the unit sets the key.
- [ ] Keys with a name-shaped caution flag (patterned, family-prefixed, printf-built, short, hook-family, or whose name parts occur as separate strings) were not documented from the string check; each needs a reader check first.
- [x] The extension keys recorded by #1942 listed all five profiles as `ignored` although STA64 acts on them; `ignored` was dropped where a profile reads the key by default (checked in code, #1945), kept for the keys that need an extension module (damage controls, quad shields, the two `module#` keys) and for `turret*` in Armada I (turrets feature off).
