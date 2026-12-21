# PR #2437: Content: team colours load from packed ODF archives (Roots red seat)

Evidence grade: read from data (the archives store each entry's folders from the data root, and the installs pack the team colour table in `ODF.fpq`); the original's archive lookup goes by base name (read from the archive format).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Path of a packed `ODF.fpq` entry | Fleet Operations 3.x and 4, Roots, any mod shipping `ODF.fpq` | Mounted under the archive's name a second time (`odf/odf/system/x.odf`), a different key from its loose twin; only the ODF index found such files | Mounted at its stored path (`odf/system/x.odf`), the key of its loose twin; a loose copy overrides it on the same key and fixed-path reads reach it. An entry stored without the archive's folder is still mounted under it | Unpacked, the archive gives the same layout; one key per file keeps every reader on the same file |
| Team colour table in Fleet Operations and Roots | Fleet Operations 3.x and 4, Roots | The packed table was not found: mission seats got no map colour and hulls, marks, the radar and the Instant Action swatches used STA64's fallback hues (the first seat drawn red since #2145) | The install's own table is read | Follows from the row above |
| A `.sta` whiteout over a packed ODF of a lower layer | mods over Fleet Operations or Roots | Did not hide the packed copy (different key) | Hides it, as it hides a loose copy | Follows from the row above |
