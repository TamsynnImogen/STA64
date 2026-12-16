# PR #2137: Roots Monitor hooks run in the original's bucket order

Evidence grade: read from the executable, static (the Roots mission loader's hook map: hash, bucket rule, growth, and the copy a poll walks).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Order of a condition monitor's hooks in a poll and in `stop()` | Roots | the order the hooks were added | the order of the loader's hash map: a hook whose id shares a bucket with an earlier hook's runs right after that bucket's hooks, a hook added again after `unhook` runs in front of its bucket's hooks, and the order regroups when the map grows | the original's bucket rule |
| A hook that an earlier hook of the same poll or `stop()` removes | Roots | skipped | still runs in that walk, gone from the next one | the loader walks a copy of its hook map |
| A hook a monitor's condition adds | Roots | first ran in the next poll | runs in the poll whose condition added it | the loader copies the hooks after the condition has run |
| A hook whose kind an earlier hook of the same walk changes | Roots | ran on the kind it had when the poll started | runs on the kind it has when the walk reaches it | the loader reads the kind per hook during the walk |
