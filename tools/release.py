#!/usr/bin/env python3
"""Release STA64 step by step (.changeset/README.md, "Releasing"). Needs `git` and a signed-in `gh`.

    python3 tools/release.py status  1.2.0-alpha.1   # what is done and which step is next
    python3 tools/release.py prepare 1.2.0-alpha.1   # changesets -> CHANGELOG.md, opens the release PR
                                                     # (a person reviews and merges it)
    python3 tools/release.py tag     1.2.0-alpha.1   # tags the merge commit; CI builds a draft release
    python3 tools/release.py android 1.2.0-alpha.1   # optional: starts the APK build; run again when it
                                                     # is done to attach the APK
    python3 tools/release.py publish 1.2.0-alpha.1   # checks the draft's files and publishes it

`prepare`, `tag` and `publish` ask before they push or publish (`--yes` skips the question,
`--dry-run` stops there). The checkout you run it from is not touched: `prepare` works in a
temporary worktree of `origin/main`.
"""
import argparse
import hashlib
import json
import subprocess
import sys
import tempfile
from pathlib import Path

from changesets import SEMVER, Error

ROOT = Path(__file__).resolve().parent.parent
PACKAGES = ("linux-x86_64.tar.gz", "linux-aarch64.tar.gz", "windows-x86_64.zip", "macos-aarch64.zip")
APK_ARTIFACT = "sta64-android-arm64-debug"


def run(*args, cwd=ROOT) -> str:
    r = subprocess.run([str(a) for a in args], cwd=cwd, capture_output=True, encoding="utf-8", errors="replace")
    if r.returncode:
        raise Error(f"{' '.join(map(str, args[:3]))}: {(r.stderr or r.stdout).strip()}")
    return r.stdout.strip()


def gh_json(*args):
    return json.loads(run("gh", *args))


def confirm(question: str, a) -> bool:
    """False on a dry run; stops unless the person agrees."""
    if a.dry_run:
        print(f"dry run, stopping before: {question}")
        return False
    if not a.yes:
        if not sys.stdin.isatty():
            raise Error(f"{question} Run it in a terminal, or pass --yes.")
        if input(f"{question} [y/N] ").strip().lower() not in ("y", "yes"):
            raise Error("stopped, nothing was pushed or published")
    return True


def branch(version: str) -> str:
    return f"release/{version}"


def remote_tag(version: str) -> str:
    """Commit of the tag on origin, or nothing."""
    out = run("git", "ls-remote", "origin", f"refs/tags/v{version}", f"refs/tags/v{version}^{{}}")
    return out.splitlines()[-1].split()[0] if out else ""


def release_pr(version: str):
    """The open or merged release PR into main, a merged one first; None without one."""
    prs = gh_json("pr", "list", "--state", "all", "--head", branch(version), "--base", "main",
                  "--json", "number,state,url,mergeCommit")
    prs = [p for p in prs if p["state"] != "CLOSED"]
    return min(prs, key=lambda p: p["state"] != "MERGED", default=None)


def draft(version: str):
    """The release of the tag, or None. Listed, as a draft has no address by tag."""
    tags = [r["tagName"] for r in gh_json("release", "list", "--limit", "50", "--json", "tagName")]
    if f"v{version}" not in tags:
        return None
    return gh_json("release", "view", f"v{version}", "--json", "isDraft,url,assets,body")


def latest_run(workflow: str, version: str, commit: str):
    runs = gh_json("run", "list", "--workflow", workflow, "--branch", f"v{version}", "--limit", "10",
                   "--json", "databaseId,status,conclusion,headSha,url")
    return next((r for r in runs if r["headSha"] == commit), None)


def missing_assets(version: str, names) -> list:
    wanted = [f"sta64-{version}-{p}" for p in PACKAGES]
    return [n for w in wanted for n in (w, w + ".sha256") if n not in names]


def update_payloads(names) -> list:
    """The unsigned updater files: the workflow attaches them, players must not get them."""
    return [n for n in names if n.startswith("update-") and n.endswith(".zip")]


def is_prerelease(version: str) -> bool:
    return "-" in version


# ---------------------------------------------------------------- steps


def prepare(a):
    run("git", "fetch", "origin", "main")
    if remote_tag(a.version):
        raise Error(f"v{a.version} is already tagged")
    pr = release_pr(a.version)
    if pr:
        raise Error(f"the release PR exists already: {pr['url']} ({pr['state'].lower()})")
    if run("git", "ls-remote", "--heads", "origin", branch(a.version)):
        raise Error(f"origin already has the branch {branch(a.version)} without a PR: open one, or delete it")
    with tempfile.TemporaryDirectory() as tmp:
        tree = Path(tmp) / "release"
        run("git", "worktree", "add", "--detach", tree, "origin/main")
        try:
            print(run(sys.executable, "tools/changesets.py", "version", a.version, cwd=tree))
            notes = run(sys.executable, "tools/changesets.py", "notes", a.version, cwd=tree)
            print(f"\n{notes}\n")
            if not confirm(f"Push {branch(a.version)} and open the release PR?", a):
                return
            run("git", "add", "-A", ".changeset", "CHANGELOG.md", cwd=tree)
            run("git", "commit", "-m", f"Release {a.version}", cwd=tree)
            run("git", "push", "origin", f"HEAD:refs/heads/{branch(a.version)}", cwd=tree)
        finally:
            run("git", "worktree", "remove", "--force", tree)
    body = (f"Moves the unreleased changesets into the {a.version} section of `CHANGELOG.md`, which becomes "
            f"the release notes.\n\nReview the wording, merge it, then run "
            f"`python3 tools/release.py tag {a.version}`. Merge nothing else in between.")
    print(run("gh", "pr", "create", "--base", "main", "--head", branch(a.version),
              "--title", f"Release {a.version}", "--body", body))
    print(f"next: review and merge it, then `python3 tools/release.py tag {a.version}`")


def tag(a):
    if remote_tag(a.version):
        raise Error(f"v{a.version} is already tagged")
    pr = release_pr(a.version)
    if not pr or pr["state"] != "MERGED":
        raise Error(f"the release PR is not merged: {pr['url']}" if pr else "no release PR: run `prepare` first")
    commit = pr["mergeCommit"]["oid"]
    run("git", "fetch", "origin", "main")
    # The check the release workflow makes, before the tag is public.
    with tempfile.TemporaryDirectory() as tmp:
        tree = Path(tmp) / "release"
        run("git", "worktree", "add", "--detach", tree, commit)
        try:
            run(sys.executable, "tools/changesets.py", "notes", a.version, cwd=tree)
        finally:
            run("git", "worktree", "remove", "--force", tree)
    print(run("git", "log", "-1", "--oneline", commit))
    if not confirm(f"Tag this commit v{a.version} and push the tag (starts the release builds)?", a):
        return
    run("git", "push", "origin", f"{commit}:refs/tags/v{a.version}")
    print(f"tagged; the builds take about an hour. Then `python3 tools/release.py publish {a.version}`")


def android(a):
    commit = remote_tag(a.version)
    if not commit:
        raise Error(f"v{a.version} is not tagged yet")
    r = latest_run("android.yml", a.version, commit)
    if not r or (r["status"] == "completed" and r["conclusion"] != "success"):
        if confirm(f"Start the Android build of v{a.version}?", a):
            run("gh", "workflow", "run", "android.yml", "--ref", f"v{a.version}")
            print("started; run this command again when it is done to attach the APK")
        return
    if r["status"] != "completed":
        print(f"still running: {r['url']}")
        return
    rel = draft(a.version)
    if not rel:
        raise Error("the APK is built, but there is no draft release to attach it to yet")
    if not rel["isDraft"]:
        raise Error(f"already published: {rel['url']}")
    if not confirm(f"Attach the APK to the draft release v{a.version}?", a):
        return
    with tempfile.TemporaryDirectory() as tmp:
        run("gh", "run", "download", r["databaseId"], "--name", APK_ARTIFACT, "--dir", tmp)
        apk = Path(tmp) / "app-debug.apk"
        named = apk.rename(Path(tmp) / f"sta64-{a.version}-android-arm64-debug.apk")
        digest = hashlib.sha256(named.read_bytes()).hexdigest()
        side = named.with_name(named.name + ".sha256")
        side.write_text(f"{digest}  {named.name}\n", encoding="utf-8", newline="\n")
        run("gh", "release", "upload", f"v{a.version}", named, side, "--clobber")
    print(f"attached {named.name}")


def publish(a):
    rel = draft(a.version)
    if not rel:
        raise Error(f"no release for v{a.version} yet: see `python3 tools/release.py status {a.version}`")
    if not rel["isDraft"]:
        raise Error(f"already published: {rel['url']}")
    names = [x["name"] for x in rel["assets"]]
    missing = missing_assets(a.version, names)
    if missing:
        raise Error(f"the draft lacks {', '.join(missing)}")
    extra = update_payloads(names)
    print(f"{rel['url']}\n\n{rel['body'].strip()}\n")
    for n in names:
        print(f"  {n}{'  (unsigned updater file, will be removed)' if n in extra else ''}")
    kind = "pre-release" if is_prerelease(a.version) else "full release"
    if not confirm(f"Have you tried the packages? Publish v{a.version} as a {kind}?", a):
        return
    for n in extra:
        run("gh", "release", "delete-asset", f"v{a.version}", n, "--yes")
    flags = ["--draft=false"] + (["--prerelease"] if is_prerelease(a.version) else [])
    print(run("gh", "release", "edit", f"v{a.version}", *flags))


def status(a):
    v, me = a.version, "python3 tools/release.py"
    commit = remote_tag(v)
    if not commit:
        pr = release_pr(v)
        if not pr:
            print(f"not started. Next: {me} prepare {v}")
        elif pr["state"] == "OPEN":
            print(f"release PR open: {pr['url']}. Next: review and merge it")
        else:
            print(f"release PR merged: {pr['url']}. Next: {me} tag {v}")
        return
    print(f"tagged: {commit[:9]}")
    rel = draft(v)
    if rel and not rel["isDraft"]:
        print(f"published: {rel['url']}")
        return
    if rel:
        print(f"draft release: {rel['url']}. Next: try the packages, then {me} publish {v}")
        return
    r = latest_run("release.yml", v, commit)
    if not r:
        print("no release build found for the tag; look at the Actions page")
    elif r["status"] != "completed":
        print(f"building ({r['status']}): {r['url']}")
    elif r["conclusion"] == "success":
        print(f"build succeeded but there is no release: {r['url']}")
    else:
        print(f"build {r['conclusion']}: {r['url']}. Next: gh run rerun {r['databaseId']} --failed")


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)
    for step in (status, prepare, tag, android, publish):
        p = sub.add_parser(step.__name__)
        p.add_argument("version", help="without the leading v, e.g. 1.2.0-alpha.1")
        if step is not status:
            p.add_argument("--yes", action="store_true", help="do not ask before pushing or publishing")
            p.add_argument("--dry-run", action="store_true", help="stop before pushing or publishing")
        p.set_defaults(step=step)
    a = ap.parse_args()
    try:
        if not SEMVER.fullmatch(a.version):
            raise Error(f"{a.version}: not a version such as 1.2.0 or 1.2.0-alpha.1 (no leading v)")
        a.step(a)
    except (Error, FileNotFoundError) as e:
        sys.exit(str(e))


if __name__ == "__main__":
    main()
