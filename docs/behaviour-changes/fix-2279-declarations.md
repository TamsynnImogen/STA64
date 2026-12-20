# PR #2317: Content: recognise quoted A2FO names and required A1Compat declarations

Evidence grade: read from the public A2FOExtensions module policy and exercised on synthetic mounts. No original-engine measurement.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| indexed module names | legacy metadata | separate parsers disagreed on quotes, suffix and empty index | match a single balanced quote pair, optional .dll and nonempty decimal indices | recognise existing descriptors without loading code |
| unmanaged presence fallback | existing opt-in rules | a mod-local file could impersonate the host | inspect the host directory only | isolate siblings and child layers |
| required A1Compat | conversions | missing on some quoted or archive declarations | read mounted layer descriptors without changing profile | honour the required conversion marker |
