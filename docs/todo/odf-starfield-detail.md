# Follow-ups from starfield graphics detail setting

- [ ] Starfield live rebuild: changing `graphics_detail` in the options menu during a match takes effect on the next map load; rebuilding the starfield shell live without a map reload is not wired yet.
- [ ] Starfield, Armada I: Armada I still reads the middle `ART_CFG.h` detail row; wire `Settings::graphics_detail` there too if Armada I detail rows should vary.
- [x] Starfield detail mapping: the original has five detail rows indexed by its own detail level; STA64's three-step setting picked rows 0, 2 and 4. (fix: the setting has five steps, one per row; saved three-step values migrate to the same rows) (done in settings-detail-five)
- [?] Starfield default: that the original's default detail level is the middle row is not measured (the Roots install's own setting selects the last row); the unset STA64 setting keeps row 2, unchanged from before.
