# Follow-ups from starfield graphics detail setting

- [ ] Starfield live rebuild: changing `graphics_detail` in the options menu during a match takes effect on the next map load; rebuilding the starfield shell live without a map reload is not wired yet.
- [x] Starfield detail mapping: the original has five detail rows indexed by its own detail level; STA64's three-step setting picked rows 0, 2 and 4. (fix: the setting has five steps, one per row; saved three-step values migrate to the same rows) (done in settings-detail-five)
