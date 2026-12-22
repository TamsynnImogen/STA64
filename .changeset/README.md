# Changesets

Every pull request adds a changeset: a short release note in a file of its own.
A release moves all of them into a new section of [CHANGELOG.md](../CHANGELOG.md).
The files have the format of pnpm's changesets; the tool is
`tools/changesets.py` (Python only, no Node).

```sh
python3 tools/changesets.py add --bump minor "Mods can now set a ship's selection bubble size with \`shieldScale\`."
```

writes `.changeset/<branch>.md`:

```markdown
---
"sta64": minor
---

Mods can now set a ship's selection bubble size with `shieldScale`.
```

## Which bump

- `patch`: a fix, or something that works better without anyone changing a mod or a habit.
- `minor`: something new, or a visible change in how the game plays or looks.
- `major`: a mod or a player's set-up that worked before must be changed.

The bump sorts the entry in the changelog. The version number itself is chosen at the release.

## How to write it

The reader is a modder: at home with ODF files, tech trees and the original
games, but not with STA64's code.

- Say what is different in the game or for a mod, and in which games or mods.
  "Fleet Operations: a ship replaced by another keeps its cloak", not
  "`transferStats` carry list follows the replace path".
- Name the ODF key, config entry, Lua call or setting a modder would use.
- For `major`, say what to change in the mod.
- One to three sentences. No crate, type, function or test names, no work
  package IDs, no pull request number (the release adds it, except to a text
  that already names some, such as `(#12, #15)`).
- The rules on game content apply (AGENTS.md, "Research and game files").

A change with nothing to tell users (refactoring, tests, CI, notes for
developers) takes an empty changeset: `python3 tools/changesets.py add --empty`.
A pull request with several unrelated changes may add several files.

A changeset does not replace `docs/behaviour-changes/<branch>.md`, which records
the exact before and after with its evidence.

## Releasing

1. On a branch from `origin/main`, run
   `python3 tools/changesets.py version <version>` (for example `1.1.0-alpha.1`).
   It adds the section to `CHANGELOG.md` and deletes the changesets. Read the
   section through, edit it where needed, and open it as a pull request.
2. After the merge, tag that merge commit: `git tag v<version> <commit>`, then
   `git push origin v<version>`.
3. The release workflow builds the packages and drafts a GitHub release with
   that section as its notes. It stops before building when the section is
   missing or a changeset is left over (another pull request merged first:
   take it into the section in a new pull request, and move the tag).
