# Behaviour changes

STA64 follows the original engines bug-compatibly. Every place where a PR
removed or changed behaviour STA64 already had is recorded, so that anyone who
relied on the old behaviour can see what it was, what it is now and why. Pure
additions are not recorded.

The records live in [docs/behaviour-changes/](behaviour-changes/), one file
per pull request, so pull requests working in parallel never edit the same
file. This page only explains them.

- A PR that removes or changes existing behaviour adds
  `docs/behaviour-changes/<branch>.md` in the same PR (the branch name without
  `wp/`, any other `/` written `-`), and carries the same table in its PR body.
- The file starts `# PR #<number>: <what changed>`. The number is known once
  the PR is open: write the file, open the PR as a draft, then put the number
  in (the docs check fails until it is there).
- Then the evidence grade and one table row per behaviour:

  ```markdown
  # PR #1234: <what changed>

  Evidence grade: <measured / read from data / read from the executable, static / not measured>.

  | key / rule | profiles | before (STA64) | after | why |
  |---|---|---|---|---|
  | `someKey` | Sta2Classic | ... | ... | ... |
  ```

- Evidence grades are those of AGENTS.md: measured / read from data / read
  from the executable, static / not measured.
- Generic descriptors only: key names are fine; no stock names, values,
  addresses or counts (clean-room rules, "Research and game files").

All records on one page, newest first:

```sh
python3 tools/doc_fragments.py behaviour
```
