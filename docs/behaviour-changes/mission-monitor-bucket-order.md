# PR #2137: Roots Monitor hooks run in the original's bucket order

Evidence grade: read from the executable, static (the Roots mission loader's hook map: hash, bucket rule, growth, and the copy a poll walks).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Order of a condition monitor's hooks in a poll and in `stop()` | Roots | the order the hooks were added | the order of the loader's hash map: a hook whose id shares a bucket with an earlier hook's runs right after that bucket's hooks, a hook added again after `unhook` runs in front of its bucket's hooks, and the order regroups when the map grows | the original's bucket rule |
