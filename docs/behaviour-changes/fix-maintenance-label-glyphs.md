# PR #2068: Use readable menu text for cached maintenance update labels

Evidence grade: measured on Linux with a private virtual display, the packaged client and a disposable signed loopback catalogue.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Main menu version | Desktop, all profiles | The default menu font displayed missing glyphs for the helper's arrow and separator | Show the installed version and “Update to” plus the offered version, or a plain separator and the status | Keep the update state readable even without colour |
| Cached status | Desktop | The menu rendered the cached prefix verbatim | Interpret only the two existing prefixes at display time | No migration of the helper or cached files |
