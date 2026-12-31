# PR #0000: Sprite tables are read as the originals read them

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
| `billboard` on a `@sprite_node`, a colour outside 0 to 1 | all | `billboard` only in lower case; the colour as written | any case; white | read from the executables, static |
