# PR #2340: AI: skip full research labs when planning ordinary pods

Evidence grade: observed the AI rejection loop in both installed Future Tense mounts and reproduced it in a synthetic one-slot lab. No original-engine comparison.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| podHardpoints and ordinary research pods | skirmish AI across profiles with attached research | treated technology eligibility as enough to enqueue a pod | skip an already committed product or full lab, keep considering other producers | avoid impossible queue requests while allowing a second lab |
