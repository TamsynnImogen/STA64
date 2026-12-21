# Content: team colours load from packed ODF archives (#2437)

- [x] An archive nested inside `ODF.fpq` (Roots ships one under `odf/system/`) is not mounted. The original never mounts it either: its hook opens one `odf.fpq` per layer and adds each entry as a plain file, never recursing into an archive (read from the hook DLL, static). Nothing to mount.
- [ ] The team colour table is read from fixed paths, path by path, so a mod's table in `odf/system/` loses to its parent's in `odf/other/`. The engine opens the bare name through its ODF search; read it through the ODF index instead.
- [?] Compare a Roots mission's player seat colour with the original at mission start (hull team panels and minimap blips).
