# PR #2994: Sprite tables are read as the originals read them

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `@include` in a sprite table | all | the included table took over the reference size, blend name and key colour in force, and what it set stayed in force afterwards | every included table starts without settings and hands none back | the originals read an included table with a reader of its own (read from the executables, static) |
| `@tmaterial`, `@reference`, `@skip` and the options of a sprite line | all | the value had to follow an equals sign at once: `@tmaterial= x` gave an empty name, `@tmaterial x` and `@anim x` were not read | a word ends at a blank or an equals sign; a blank before the sign leaves the value empty | the originals' word reader (read from the executables, static) |
| directive names | all | matched as whole words | known by their first letters: six for `@tmaterial`, the whole word for the others, whatever follows | read from the executables, static |
| `#` and `//` later in a line of a sprite table | all | cut the rest of the line off | only a line that starts with `#` is a comment; the rest of a sprite line is read as options | read from the executables, static |
| numbers of a sprite line, `@reference` sizes, keys of `u_offset`, `v_offset` and `width` | all | read with their fraction | whole numbers: the fraction is dropped | the originals read integers (read from the executables, static) |
| `@referenceWidth` or `@referenceHeight` alone | all | the other axis took the same size | the other axis is 256 | the originals' default (read from the executables, static) |
| a particle's sprite in a table without a reference size | all | 128 | 256 | one default for everything (read from the executables, static) |
| a `@sprite_node` whose sprite stands further down, an emitter whose sprite node stands further down | all | found | not found: the node draws nothing, the emitter is not made | the originals bind the name at the line (read from the executables, static) |
| a sprite, sprite node or animation defined again after a line has used it | all | the earlier line showed the new definition | the earlier line keeps the one it took; lookups by name find the new one | read from the executables, static |
| `@animation` with fewer than two keys | all | played its one key | does not exist | the originals refuse it (read from the executables, static) |
| key times of `offset`, `u_offset`, `v_offset` and `width` animations | all | kept when a gap was long | always evenly spaced | the originals store times for visibility and colour only (read from the executables, static) |
| a lone `v_offset` key | Armada II family | scaled by the reference height | scaled by the reference width | read from the executable, static |
| lines inside an `@animation` or `@emitter` block | all | a value had to follow an equals sign; `#` and `//` cut a line off; blank lines were passed over | words end at a blank or an equals sign as everywhere; only a line starting with `#` is passed over; a blank line counts as a line (among keys it is a key: numbers of zero, a colour that of the key before it, which is STA64's choice where the original's value was not determined) | read from the executable, static |
| an `@animation` block without a `@keyframes` line | all | ended at the first line that is not an option, without keys | runs on to the next `@keyframes` line: it takes the keys that follow, and the animations between do not exist | read from the executable, static |
| the keys of an `@animation` | all | a line that could not be read was passed over and a line starting with `@` ended the keys | exactly as many lines as declared are keys; a number that is not there is 0 | read from the executable, static |
| a colour key of an `@animation` outside 0 to 1 | all | held to the range | white | read from the executable, static |
| `color` as the field of an `@animation` | all | read as `colour` | not a field: the animation does not exist | the originals know `colour` only (read from the executables, static) |
| the lines after an `@animation` that is refused (fewer than two keys, unknown field) | all | passed over | read as lines of the table | read from the executables, static |
| an `@emitter` without a sprite node that stands above its `sprite` line | all | stood in the table and hid an older emitter of the same name; as a cloud it counted toward the sphere of the model that names it | is not made; the older emitter stays, and a cloud that is not made no longer counts toward the model's sphere | read from the executable, static |
| `type` of an `@emitter` with an unknown word | all | `spray` | the kind in force stays | read from the executable, static |
| what a sprite table's reader could not take as written | all | counted, not shown | written to the log with file and line each time the tables are loaded | a sprite node above its sprite is otherwise lost without a word |
| `billboard` on a `@sprite_node`, a colour outside 0 to 1 | all | `billboard` only in lower case; the colour as written | any case; white | read from the executables, static |
