---
"sta64": minor
---

Sprite tables are read as the original games read them: a table pulled in with `@include` no longer takes over the blend name, key colour and reference size of the table that includes it (and hands none back), `@tmaterial additive` works without an equals sign, a `#` in the middle of a line is no comment, and an `@animation` with a single key does not exist. A `@sprite_node` whose sprite is defined only further down is not drawn, as in the originals; in Armada I and II this hides the sprites on damaged sensors that the stock tables define in that order. What a table's reader cannot take as written, such as a sprite node above its sprite, is now written to the log with file and line.
