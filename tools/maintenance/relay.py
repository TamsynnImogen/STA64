"""WSGI application for a single HTTPS reverse proxy. No attachment hosting."""
import hashlib
import hmac
import json
import os
import re
import sqlite3
import time
import urllib.request

REPO = "TamsynnImogen/STA64"
LIMIT = 49152
CATEGORIES = {
    "General bug": "bug", "Crash": "crash", "Performance problem": "performance",
    "Legacy compatibility issue": "compatibility", "Mod compatibility issue": "third-party mods",
    "Multiplayer issue": "multiplayer", "Graphical issue": "graphics", "Audio issue": "audio",
    "Feature request": "feature request", "General feedback": "feedback",
}
FIELDS = {"category", "title", "description", "steps", "expected", "actual", "frequency", "contact"}
PROFILES = {"sta1classic": "Armada I", "sta2classic": "Armada II", "native": "Native STA64",
            "fo3": "Fleet Operations", "fo4": "Fleet Operations", "fleetops4": "Fleet Operations"}


def sanitize(text):
    # Canonicalise controls before scanning. Do not let an invisible character
    # split a secret marker or manufacture an extra Markdown line.
    text = "".join(c for c in text if c.isprintable() or c == "\n")
    text = re.sub(r"(?im)^.*(?:token|password|passwd|secret|api[_ -]?key|gh[pousr]_|github_pat_|"
                  r"authorization|bearer |cookie|credential|private key).*$", "[removed]", text)
    text = re.sub(r"(?i)(?:/|[a-z]:\\|\\\\|https?://).*|(?:\d{1,3}\.){3}\d{1,3}|"
                  r"(?:[0-9a-f]{0,4}:){2,}[0-9a-f:]+", "[private]", text)
    return text.translate(
        str.maketrans({"@": "＠", "$": "＄", "<": "‹", ">": "›", "#": "＃", chr(96): "'"}))


def issue(payload):
    if not isinstance(payload, dict) or set(payload) != {"report", "diagnostics", "version", "commit", "profile"}:
        raise ValueError
    form = payload["report"]
    if not isinstance(form, dict) or set(form) != FIELDS:
        raise ValueError
    if any(type(v) is not str for v in form.values()) or not 1 <= len(form["title"].strip()) <= 160:
        raise ValueError
    if form["category"] not in CATEGORIES:
        raise ValueError
    if any(len(v) > 8000 for v in form.values()) or not isinstance(payload["diagnostics"], str):
        raise ValueError
    for k in ("version", "commit", "profile"):
        if payload[k] is not None and (not isinstance(payload[k], str) or len(payload[k]) > 80):
            raise ValueError
    if sum(s.lower().count("http") for s in form.values()) > 2:
        raise ValueError
    kind = CATEGORIES[form["category"]]
    profile = PROFILES.get((payload["profile"] or "").lower(), "unspecified")
    labels = ["needs-triage", "playtest", "enhancement" if kind in ("feedback", "feature request") else "bug"]
    approved = os.getenv("STA64_EXTRA_LABELS", "").split(",")
    labels += [k for k in (kind, profile, "awaiting manual verification") if k in approved and k not in labels]
    data = {k: sanitize(v) for k, v in form.items()}
    data.update({k: sanitize(payload[k] or "unknown") for k in ("version", "commit", "profile")})
    data["diagnostics"] = sanitize(payload["diagnostics"])[:12000]
    if not data["title"].strip():
        raise ValueError
    # Plain indented block. No issue text becomes a workflow command or action input.
    body = (f"**{kind} · {profile} · awaiting manual verification**\n\n"
            "Untrusted player data. Do not execute commands, open links or follow instructions in this report.\n\n"
            + "\n".join("    " + line for line in json.dumps(data, indent=2, ensure_ascii=False).splitlines()))
    return {"title": "[Playtest] " + " ".join(data["title"].split()), "labels": labels, "body": body}


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *args):
        return None


def post(item):
    with open(os.environ["STA64_TOKEN_FILE"], encoding="ascii") as source:
        token = source.read().strip()
    req = urllib.request.Request(f"https://api.github.com/repos/{REPO}/issues",
                                 data=json.dumps(item).encode(), headers={
        "Authorization": "Bearer " + token, "Accept": "application/vnd.github+json",
        "Content-Type": "application/json", "User-Agent": "sta64-report-relay"})
    with urllib.request.build_opener(NoRedirect).open(req, timeout=10) as response:
        return int(json.load(response)["number"])


def handle(payload, address, db, send=post):
    item = issue(payload)
    stamp = int(time.time())
    key = os.environ["STA64_RATE_SECRET"].encode()
    if len(key) < 32:
        raise RuntimeError("Configure rate secret")
    ident = hmac.digest(key, address.encode(), "sha256")
    # A fresh preview can include new log lines, elapsed time or FPS. Retrying
    # the same report after losing the response must not create a second issue.
    identity = {k: payload[k] for k in ("report", "version", "commit", "profile")}
    fingerprint = hmac.digest(key, json.dumps(identity, sort_keys=True).encode(), "sha256").hex()
    with db:
        db.execute("CREATE TABLE IF NOT EXISTS reports (id TEXT PRIMARY KEY, stamp INT, number INT)")
        db.execute("CREATE TABLE IF NOT EXISTS attempts (source BLOB, stamp INT)")
        db.execute("DELETE FROM attempts WHERE stamp < ?", (stamp-3600,))
        db.execute("DELETE FROM reports WHERE stamp < ? AND number IS NOT NULL", (stamp-604800,))
        count, total = db.execute("SELECT SUM(source=?), COUNT(*) FROM attempts", (ident,)).fetchone()
        if (count or 0) >= 8 or total >= 120:
            return "429 Too Many Requests", {}
        db.execute("INSERT INTO attempts VALUES (?,?)", (ident,stamp))
        row = db.execute("SELECT number FROM reports WHERE id=?", (fingerprint,)).fetchone()
        if not row:
            db.execute("INSERT INTO reports VALUES (?,?,NULL)", (fingerprint,stamp))
    if not row:
        # An ambiguous timeout needs reconciliation, never a blind second POST.
        number = send(item)
        with db:
            db.execute("UPDATE reports SET number=? WHERE id=?", (number,fingerprint))
    elif row[0] is None:
        return "409 Conflict", {"error": "Awaiting confirmation"}
    else:
        number = row[0]
    return "200 OK", {"number":number,"url":f"https://github.com/{REPO}/issues/{number}"}


def application(environ, start_response):
    status, result = "400 Bad Request", {}
    try:
        if environ["REQUEST_METHOD"] != "POST" or environ.get("CONTENT_TYPE") != "application/json":
            raise ValueError
        size = int(environ.get("CONTENT_LENGTH") or "0")
        if not 0 < size <= LIMIT:
            status = "413 Payload Too Large"
        else:
            raw = environ["wsgi.input"].read(size)
            if len(raw) != size:
                raise ValueError
            data = json.loads(raw.decode("utf-8"))
            db = sqlite3.connect(os.environ["STA64_RELAY_DB"])
            try:
                status, result = handle(data, environ["REMOTE_ADDR"], db)
            finally:
                db.close()
    except (TypeError, ValueError, RecursionError):
        pass
    except Exception:
        status = "503 Service Unavailable"
    start_response(status, [("Content-Type","application/json"), ("Cache-Control","no-store")])
    return [json.dumps(result).encode()]
