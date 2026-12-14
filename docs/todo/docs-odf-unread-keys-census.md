# ODF keys no target game reads (string check)

## Follow-ups

- [ ] `constructionChunks`: no target game reads it, but STA64 applies a built-in default chunk count to the construction effect of every unit in every profile and look (not gated) that does not set it; decide whether stock profiles keep that default or the effect follows the original (#1763).
- [ ] Keys with a name-shaped caution flag (patterned, family-prefixed, printf-built, short, hook-family, or whose name parts occur as separate strings) were not documented from the string check; each needs a reader check first.
- [x] The extension keys recorded by #1942 list all five profiles as `ignored` although STA64 acts on them when a mod sets them; the README defines `ignored` as "STA64 takes nothing". Drop `ignored` there as in this PR's four extension keys.
