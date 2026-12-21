# Content: team colours load from packed ODF archives (#2437)

- [ ] An archive nested inside `ODF.fpq` (Roots ships one under `odf/system/`) is not mounted. Its files, including a second copy of the team colour table, are not seen; find out whether the original's hook mounts it and in which order before mounting it.
- [ ] The team colour table is read from fixed paths, path by path, so a mod's table in `odf/system/` loses to its parent's in `odf/other/`. The engine opens the bare name through its ODF search; read it through the ODF index instead.
- [?] Compare a Roots mission's player seat colour with the original at mission start (hull team panels and minimap blips).
