# PR #2032: Fail incomplete mission reports while listing every readable map

Evidence grade: reproduced with the packaged Linux client and a missing installation. Synthetic CLI coverage exercises both positive and negative outcomes.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Mission report exit code | All profiles, command line | An empty mount or unreadable map could return success | Return 1 if no candidate maps exist or a candidate cannot be inspected. Still report the other maps | Packaging checks must detect incomplete installations |
| Script resolution | All profiles | Scriptless and legacy-only maps listed | Continue treating both as valid inventory entries | A mission inventory is separate from a gameplay verdict |
