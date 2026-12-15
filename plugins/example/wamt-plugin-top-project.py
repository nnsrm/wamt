#!/usr/bin/env python3
"""Example wamt plugin: which project won the week, and how many days it took.

Protocol (see crates/wamt-core/src/plugin/protocol.rs):
  stdin  : one Request  {"command": "...", "args": {"days": 7, "db": "/path/to/wamt.db"}}
  stdout : one Response {"title": "...", "columns": [...], "rows": [[...]]}
  stderr : anything for the human; a non-zero exit becomes WamtError::Plugin

Install it with:  cp plugins/example/wamt-plugin-*.py ~/.local/share/wamt/plugins/
                  chmod +x ~/.local/share/wamt/plugins/wamt-plugin-top-project.py
"""
import json
import sqlite3
import sys

request = json.load(sys.stdin)
days = int(request.get("args", {}).get("days", 30))
db = request["args"]["db"]

# i64::MIN-ish: "everything" when days <= 0
since = -9223372036854775808 if days <= 0 else None
where = "" if since is None else "WHERE s.start >= ?"
params = () if since is None else (since,)

sql = f"""
SELECT p.code,
       SUM(COALESCE(s.end, strftime('%s','now')) - s.start) AS secs,
       COUNT(DISTINCT date(s.start, 'unixepoch', 'localtime')) AS days
FROM session s
JOIN task t   ON t.id = s.task_id
JOIN project p ON p.id = t.project_id
{where}
GROUP BY p.code
ORDER BY secs DESC
"""

try:
    con = sqlite3.connect(db)
    rows = con.execute(sql, params).fetchall()
except sqlite3.Error as exc:
    print(f"plugin could not read {db}: {exc}", file=sys.stderr)
    sys.exit(1)


def hhmmss(total):
    total = int(total or 0)
    return f"{total // 3600:02d}:{total % 3600 // 60:02d}:{total % 60:02d}"


json.dump(
    {
        "title": f"Projects by hours (python plugin, last {days} days)",
        "columns": ["project", "worked", "days touched"],
        "rows": [[code, hhmmss(secs), str(ndays)] for code, secs, ndays in rows],
    },
    sys.stdout,
)
