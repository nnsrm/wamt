<p align="center">
  <img src=".github/wamt.png" width="160" alt="the wamt logo: a pocket watch held up in the dark">
</p>

# wamt

A small work log: start a timer on a task, stop it, keep every span in SQLite,
and then answer the question you actually care about — *where did the hours
go?*

**This is a personal tool.** One database on your own machine, no accounts, no
server, no sync, no shared views. It is written for the way one person works,
which is why the name matching is forgiving and the interface is small.

<video src=".github/v010.webm" width="720" controls></video>

48 seconds of the window in v0.1.0, no sound. If your viewer does not play the
clip, it is in the repository at [.github/v010.webm](.github/v010.webm).

## Start here

```sh
cargo run -p wamt-cli -- start billing docs   # start the timer
cargo run -p wamt-cli -- now                  # what is running, for how long
cargo run -p wamt-cli -- stop                 # stop it
cargo run -p wamt-cli -- report day           # where today went

cargo run -p wamt-gui                         # the same, as a window
```

Nothing to set up: the database is created on the first run in the platform data
dir, and `--db /tmp/wamt.db` points one run at another file.

To build all of it and run the tests:

```sh
cargo build --workspace          # core + cli + gui
cargo test  -p wamt-gui -p wamt-core
```

A claim about how the window looks is checked by looking, not by description:

```sh
scripts/seed-shot-db.sh          # a throwaway database full of hours
scripts/xvfb-shot.sh 1000        # one PNG of the window, 1000 px wide
```

`xvfb-shot.sh` opens the built window on a private Xvfb display at the size you
name and captures it with `import -window`; the shots a change was checked
against are kept under `docs/shots/`.

## Commands

| command                                                   | what it does                                                |
| --------------------------------------------------------- | ----------------------------------------------------------- |
| `start <PROJECT> [task] [--switch]`                       | start the timer; `--switch` stops whatever is running first |
| `stop [PROJECT] [task]`                                   | stop the timer; the names are checks, not selectors         |
| `now`                                                     | what is running and for how long                            |
| `list projects` / `list tasks <PROJECT>`                  | what exists                                                 |
| `report day\|weekday\|project\|task\|habits\|names [-d DAYS]` | the tables                                              |
| `export [-d DAYS] [-o PATH]`                              | the log as csv, for a spreadsheet or any other program       |
| `plugins` / `plugin <name>`                               | list and run plugins                                        |
| `data path` / `data reset --yes`                          | where the data is; delete the rows and the settings         |

You do not have to remember how a project was named:

- `billing`, `Billing` and `BILLING` are one project — names are stored
  uppercase, tasks lowercase, and only letters, digits, spaces and `- . _` are
  allowed.
- Half a name is enough: `web` and `web app 001` both find `WEBAPP001`,
  `developmnt` is `development`, `doc` is `documentation`.
- A name that matches nothing starts a new project. A name that could mean two
  projects is refused instead of guessed; for a task it is kept as typed,
  because one more task row costs less than throwing away the hour.
- The window prints, under the input row, what your half-typed cells point at.

`export` writes the log as csv: one row per session, oldest first, times as the
plain unix seconds the database holds, `day` as your local calendar day, and
`worked` empty for a session that is still running. `--days 7`, `--out log.csv`.

## The window

`cargo run -p wamt-gui` shows what is running, today's sessions as a table, and
one input row under it: a project, a task, `hh:mm` times, then `Add` (or Enter
in the last cell). An empty time cell means *now* — how you log the span you are
in, and how you close a timer you forgot to stop. Down the left run the last
fourteen days as cards, today on top, tinted against the busiest day on show so
the gaps read as gaps; the bottom row says how many to show. A click on a card
hands the day summary under the table to that day — the open card wears an
accent edge — and clicking it again, or today's card, hands it back to today. Narrow the window
below 880 logical pixels and it becomes the other frame: the cards lie in a
strip across the top of the body, scrolling sideways for the days the width
cannot hold, the `START` and `END` cells and columns leave the rows, `WORKED` moves against the buttons, and the last cell, the one Enter
writes the row from, becomes the task — so a narrow window has no time cells,
and rows get their times from a wide window or from the CLI. The
body never grows past 1300 pixels: it stops there and centres itself, so a 4k
panel shows a column rather than a stretch.

Every row has `edit` and `x`. `edit` loads the row into the input cells down to
the second and turns `Add` into `Save`, which rewrites that same row; both times
empty is refused, `Cancel` leaves the row alone. `hh:mm` means *today*, so a row
that started yesterday cannot be fixed here yet — see the midnight item in
`todo.md`.

Along the bottom, pick lists set the colour of the window (`system`, `light`,
`dark`), the accent that highlights it (`system` plus the nine colours GNOME 47
offers), how many days the sidebar shows, and the sound. A pick is written to
`settings.toml` at once, so there is no Apply button. The theme's `system`
asks the desktop whether it wants dark — the colour scheme on KDE,
`color-scheme` on GNOME, one registry key on Windows, one preference on macOS
— and the accent's `system` hands the colour back to the same kind of probe:
the selection colour on KDE, `accent-color` on GNOME, `AccentColor` on
Windows. A saved accent — `system` included — outranks `WAMT_ACCENT=#rrggbb`,
which only speaks when the file holds no accent at all. macOS keeps this
window's own accent until there is a public way to read Apple's. The window's
background is mixed a few percent towards the accent: a little darker on the
light ramp, a little lighter on the dark one. The day cards tint against that
background with the accent mixed towards grey, so a heavier day still reads
as more hours than its neighbours in both themes: darker on light, lighter on
dark. The sound is labelled `(not yet)`: the key is stored, nothing plays it.
The font comes from the desktop — KDE, then GNOME, then `fc-match
sans-serif` — and `WAMT_FONT=<family>` overrides it.

The logo and every icon the project ships are cut from one drawing:
[docs/icons.md](docs/icons.md).

## Where the data lives

One directory holds everything, and `wamt data path` prints where it is:
`~/.local/share/wamt/` on Linux, `~/Library/Application Support/wamt/` on
macOS, `%APPDATA%` on Windows. Inside it sit the database and
`settings.toml`, and `wamt data reset --yes` throws away the rows *and* the
file.

`settings.toml` holds every setting, one key per line, all values strings; a
file this build cannot read counts as an empty one:

```toml
theme = "dark"
days = "30"
sound = "on"
accent = "#3584e4"
database = "/home/you/.local/share/wamt/wamt.db"
```

`theme` is `system`, `light` or `dark`; `days` one of `7`, `14`, `30`; `sound`
`off` or `on`; `accent` the word `system` or a `#rrggbb`; `database` a path.
A key holding anything else is replaced by the default the window shows.

The database file, precedence highest wins: `--db <path>` → the `database` key
of `settings.toml` → `$WAMT_DB` → `$WAMT_DATA_DIR/wamt.db` → the platform data
dir (`~/.local/share/wamt/wamt.db` on Linux,
`~/Library/Application Support/wamt/wamt.db` on macOS, `%APPDATA%` on
Windows). The file beats the variables because that key is what the in-app
choice writes.

Both front-ends take `--db <path>`. The window needs it as much as the CLI does:
without it a second window opens the database you work in every day.

Which rule each variable follows:

| variable                | what beats it                                              |
| ----------------------- | ---------------------------------------------------------- |
| `WAMT_ACCENT=#rrggbb`   | any accent saved in the file, `system` included            |
| `WAMT_DB=<file>`        | `--db` and the file's `database` key                       |
| `WAMT_DATA_DIR=<dir>`   | nothing — it moves the whole data dir, file included       |
| `WAMT_FONT=<family>`    | nothing — the settings file holds no font                  |

## Plugins

A plugin is any executable named `wamt-plugin-<name>` inside
`<data dir>/plugins/`. wamt writes one JSON request to its stdin, the plugin
writes one JSON response to its stdout, and exits 0:

```jsonc
// in  {"command": "report", "args": {"days": 30, "db": "/path/to/wamt.db"}}
// out {"title": "...", "columns": ["a", "b"], "rows": [["x", "1"]]}
```

Anything the plugin prints to stderr is shown to you; a non-zero exit code
becomes `WamtError::Plugin`. Try the example:

```sh
mkdir -p "${XDG_DATA_HOME:-$HOME/.local/share}/wamt/plugins"
cp plugins/example/wamt-plugin-top-project.py "${XDG_DATA_HOME:-$HOME/.local/share}/wamt/plugins/"
chmod +x "${XDG_DATA_HOME:-$HOME/.local/share}/wamt/plugins/wamt-plugin-top-project.py"
cargo run -p wamt-cli -- plugin top-project --days 0
```

`plugins/obsidian/wamt-plugin-obsidian-export.py` writes the log out as markdown
a vault can ingest: one `#` heading per local day, newest first, a
`| project | task | start | end | worked |` table under it and a `total` row per
day; a running timer gets empty cells instead of an invented duration. Install
it the same way, then run `wamt plugin obsidian-export --command export
--days 0`. The CLI only forwards `days` and `db`, so the file lands in
`<data dir>/exports/wamt-<YYYY-MM-DD>.md` unless the request carries an `out`
path.

## How the code is laid out

```
crates/
  wamt-core/   the rules: model, SQLite store, reports, plugin protocol
  wamt-cli/    the terminal front-end  (clap)
  wamt-gui/    the window front-end    (iced; clap only to read --db)
plugins/
  example/     a python plugin, copy it into the plugins dir to try it
  obsidian/    a python plugin, writes the log as markdown a vault can ingest
archive/
  legacy-single-crate/   the original single-crate version, kept for reference
```

Two rules keep this from rotting:

1. `wamt-core` never mentions `iced` or `clap`. If it did, `cargo build` for the
   CLI would compile a GPU renderer.
2. `wamt-cli` and `wamt-gui` never talk to each other. Both talk to `wamt-core`.
   If a feature forces you to touch the CLI *and* the GUI, the boundary is
   wrong.

## Packaging

One tarball of the repository feeds both specs; each unpacks as `wamt-0.1.0/`
and builds one package: `wamt-cli` for the terminal tool, `wamt-gui` for the
window.

```bash
sudo dnf install rpm-build desktop-file-utils rpmlint
mkdir -p ~/rpmbuild/SOURCES
git archive --prefix=wamt-0.1.0/ -o ~/rpmbuild/SOURCES/wamt-0.1.0.tar.gz HEAD
rpmbuild -bb packaging/rpm/wamt-cli.spec
rpmbuild -bb packaging/rpm/wamt-gui.spec
rpmlint ~/rpmbuild/RPMS/x86_64/wamt-*.rpm
sudo dnf install ~/rpmbuild/RPMS/x86_64/wamt-cli-0.1.0-1.fc45.x86_64.rpm \
                 ~/rpmbuild/RPMS/x86_64/wamt-gui-0.1.0-1.fc45.x86_64.rpm
```

`git archive` ships `HEAD`, so uncommitted work is missing from the tarball.
While the tree is dirty, archive it instead, from the parent directory:

```bash
tar --exclude=target --exclude=.git \
    --transform 's,^wamt,wamt-0.1.0,' \
    -czf ~/rpmbuild/SOURCES/wamt-0.1.0.tar.gz wamt
```

## Cleaning up

```bash
cargo clean                      # all of target/  (6.1G)
cargo clean --release            # only the release profile
cargo clean -p wamt-gui          # one crate, keeps the rest
rm -rf ~/rpmbuild/{BUILD,BUILDROOT,RPMS,SRPMS}   # keep SOURCES if you want the tarball
rm -rf ~/.cargo/registry/cache ~/.cargo/registry/src   # 883M of .crate downloads +
                                                       # unpacked sources, re-fetched
                                                       # on the next build
```

## Crates used

- `rusqlite` (bundled SQLite) — storage
- `chrono` — local dates, so "today" means your today
- `clap` — CLI argument parsing
- `iced` — GUI
- `serde` + `serde_json` — the plugin protocol
- `toml` — `settings.toml`
- `directories-next` — the right data dir on every OS
- `thiserror` — hand-written error enum
