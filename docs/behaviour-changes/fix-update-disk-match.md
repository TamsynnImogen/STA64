# PR #2033: Match Windows staging paths to their local volume for update space checks

Evidence grade: static analysis of canonical Windows paths and the sysinfo volume enumeration, plus two isolated Windows path tests cross-compiled for i686 and run under Wine on Linux. Windows runtime acceptance is outstanding.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Staging disk selection | Windows engine and managed mod updates | A canonical drive prefix could miss the normal drive-letter mount | Compare equivalent local drive forms while keeping component boundaries and the longest matching mount | Check available space on the staging volume before download |
| Unknown mounts | Desktop | Block staging | Still block staging | Preserve the free-space guard |
