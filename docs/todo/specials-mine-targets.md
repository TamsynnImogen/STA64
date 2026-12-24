# Mine targets

- [ ] Armada II family: a mine takes the first unit its area search meets, STA64 takes the nearest one in reach; visible only when several enemies are in reach on the same tick (read from the executables, static).
- [?] Fleet Operations and Roots: a unit with `invalidAsTarget` set is still left out by STA64's mines. The original's mine search has no test of its own for it; whether the hooks refuse such a unit through its relation test was not read.
