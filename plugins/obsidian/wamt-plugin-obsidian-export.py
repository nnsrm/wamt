#!/usr/bin/env python3
"""wamt plugin: write the work log as a markdown file a vault can ingest.

Protocol (see crates/wamt-core/src/plugin/protocol.rs):
  stdin  : one Request  {"command": "export",
                         "args": {"days": 0, "db": "/path/to/wamt.db",
                                  "format": "markdown", "out": "/path/out.md"}}
  stdout : one Response {"title": "...", "columns": [...], "rows": [[...]]}
  stderr : anything for the human; a non-zero exit becomes WamtError::Plugin

Only `days` and `db` reach a plugin from the command line (Command::Plugin in
crates/wamt-cli/src/main.rs), so `out` needs a default the CLI can live with:
<data dir>/exports/wamt-<YYYY-MM-DD>.md, where <data dir> is the one
crates/wamt-core/src/paths.rs would pick. The path always goes into the title.

Install it with:  cp plugins/obsidian/wamt-plugin-*.py ~/.local/share/wamt/plugins/
                  chmod +x ~/.local/share/wamt/plugins/wamt-plugin-obsidian-export.py
"""
import json
import os
import sqlite3
import sys
from datetime import datetime, timedelta

USAGE = "usage: wamt plugin obsidian-export --command export [--days N]"
TABLE_HEADER = """| project | task | start | end | worked |
|---|---|---|---|---|"""


def die(message):
    print(f"{message}\n{USAGE}", file=sys.stderr)
    sys.exit(1)


def data_dir():
    """The same precedence as paths::data_dir, without Rust."""
    from_env = os.environ.get("WAMT_DATA_DIR")
    if from_env:
        return from_env
    base = os.environ.get("XDG_DATA_HOME") or os.path.expanduser("~/.local/share")
    return os.path.join(base, "wamt")


def cell(text):
    return str(text).replace("|", "\\|")


def hhmm(secs):
    return datetime.fromtimestamp(secs).strftime("%H:%M")


def hhmmss(total):
    return f"{total // 3600:02d}:{total % 3600 // 60:02d}:{total % 60:02d}"


def row(code, task, start, end):
    clock = "" if end is None else hhmm(end)
    worked = "" if end is None else hhmmss(end - start)
    return f"| {cell(code)} | {cell(task)} | {hhmm(start)} | {clock} | {worked} |"


request = json.load(sys.stdin)
args = request.get("args", {})

if request.get("command", "") != "export":
    die(f"this plugin only answers --command export, not '{request.get('command', '')}'")

fmt = args.get("format", "markdown")
if fmt != "markdown":
    die(f"'{fmt}' is not a format this plugin writes; the only one is markdown")

db = args.get("db")
if not db:
    die("no database path in the request")

days = int(args.get("days", 0))
since = None
if days > 0:
    midnight = datetime.now().replace(hour=0, minute=0, second=0, microsecond=0)
    since = int((midnight - timedelta(days=days)).timestamp())

out = os.path.abspath(args.get("out") or os.path.join(
    data_dir(), "exports", f"wamt-{datetime.now():%Y-%m-%d}.md"
))

sql = f"""
SELECT p.code, t.name, s.start, s.end
FROM session s
JOIN task t    ON t.id = s.task_id
JOIN project p ON p.id = t.project_id
{"" if since is None else "WHERE s.start >= ?"}
ORDER BY s.start
"""

try:
    con = sqlite3.connect(db)
    sessions = con.execute(sql, () if since is None else (since,)).fetchall()
except sqlite3.Error as exc:
    die(f"plugin could not read {db}: {exc}")

by_day = {}
for code, task, start, end in sessions:
    by_day.setdefault(datetime.fromtimestamp(start).date().isoformat(), []).append(
        (code, task, start, end)
    )

blocks = []
totals = []
for day in sorted(by_day, reverse=True):
    lines = []
    hours = {}
    for code, task, start, end in by_day[day]:
        lines.append(row(code, task, start, end))
        if end is not None:
            key = (code, task)
            hours[key] = hours.get(key, 0) + (end - start)
    lines.append(f"| total |  |  |  | {hhmmss(sum(hours.values()))} |")
    blocks.append("\n".join([f"# wamt {day}", "", TABLE_HEADER] + lines))
    for (code, task), secs in sorted(hours.items()):
        totals.append([day, code, task, hhmmss(secs)])

os.makedirs(os.path.dirname(out), exist_ok=True)
with open(out, "w") as handle:
    handle.write("\n\n".join(blocks) + ("\n" if blocks else ""))

json.dump(
    {
        "title": f"wrote {out} ({len(by_day)} days)",
        "columns": ["day", "project", "task", "hours"],
        "rows": totals,
    },
    sys.stdout,
)
