# PR #2447: Keep completed hook technology rules before a broken object attribute

The later hook kept construction choices defined before an interrupted object in our test trees. An include stopped at its own bad object and the enclosing file continued. A closed value containing a literal opening bracket still allowed subsequent includes. See #2444.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Missing XML attribute quote | Technology XML readers | The reported key could be the next tag's value, one line later | When the failed attribute follows a swallowed tag, identify the earlier attribute, element and source line. Also name the attribute at end of file | The original source of the error must be identifiable without printing document contents |
| Unusable replacement tree | All | The warning implied a previous tree was available even when the initial load failed | Report whether a tree is still active and keep the original error from any included file | An empty ruleset and an unchanged valid tree have different effects on production |
| Unclosed top-level object ODF quote that runs into a requirement | Fleet Operations 4 and Roots | STA64 discarded all rules from the tree, including valid earlier restrictions | Keep complete entries before the interruption, identify its file and line, and resume the caller after an include. Other malformed tags, cycles and unusable replacements still fail | Opening a file is insufficient evidence of a rule taking effect. The original construction menu exposed an allowed item before the interruption and after returning to the caller, while omitting it later in the same file |
