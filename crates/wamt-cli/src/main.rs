//! wamt-cli: argument parsing and printing. Nothing else.
//!
//! If you find yourself writing `if` logic about sessions here, it belongs in
//! wamt-core: the GUI needs the same rules and cannot read this file.

mod console;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand, ValueEnum};
use serde_json::json;

use wamt_core::analysis::{
    first_start_per_day, hours_by_day, hours_by_project, hours_by_task, hours_by_weekday,
    suspicious_names,
};
use wamt_core::export::sessions_csv;
use wamt_core::plugin::{self, Request};
use wamt_core::time::{self, fmt_moment};
use wamt_core::{Hour, SqliteStore, paths};

#[derive(Parser)]
#[command(
    name = "wamt",
    version,
    about = "Work log: what I did, what I meant to do, and where the hours went."
)]
struct Cli {
    /// Database file. Defaults to the `database` key of settings.toml, else
    /// $WAMT_DB, else <platform data dir>/wamt/wamt.db
    #[arg(long, global = true, value_name = "PATH")]
    db: Option<PathBuf>,

    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Start the timer on a task. Creates the project and task if new.
    Start {
        /// e.g. billing
        project: String,
        /// e.g. development. Defaults to "work".
        task: Option<String>,
        /// Stop whatever is running and start this instead.
        #[arg(long)]
        switch: bool,
    },
    /// Stop the running timer. The names are optional checks, not selectors.
    Stop {
        project: Option<String>,
        task: Option<String>,
    },
    /// What is running right now, and for how long.
    Now,
    #[command(subcommand)]
    List(ListWhat),
    /// Reports. kind: day, weekday, project, task, habits, names
    Report {
        kind: Option<ReportKind>,
        /// Window in days (0 = everything).
        #[arg(short, long, default_value_t = 30)]
        days: i64,
        /// Max edit distance for kind=names.
        #[arg(long, default_value_t = 2)]
        max_distance: usize,
    },
    /// Write the log out as csv, so the data outlives the program.
    Export {
        /// Window in days (0 = everything).
        #[arg(short, long, default_value_t = 0)]
        days: i64,
        /// Write to this file instead of standard output.
        #[arg(short, long, value_name = "PATH")]
        out: Option<PathBuf>,
    },
    /// List installed plugins.
    Plugins,
    /// Run one plugin and print its table.
    Plugin {
        name: String,
        #[arg(long, default_value = "report")]
        command: String,
        #[arg(short, long, default_value_t = 30)]
        days: i64,
    },
    #[command(subcommand)]
    Data(DataWhat),
}

#[derive(Subcommand)]
enum ListWhat {
    /// Every project code on record.
    Projects,
    /// Every task of one project.
    Tasks { project: String },
}

#[derive(Subcommand)]
enum DataWhat {
    /// Where the data lives.
    Path,
    /// Delete every project, task, session and setting.
    Reset {
        /// Do it without asking.
        #[arg(long)]
        yes: bool,
    },
}

#[derive(Clone, Copy, ValueEnum)]
enum ReportKind {
    Day,
    Weekday,
    Project,
    Task,
    /// When you first press start each day.
    Habits,
    /// Names that look like typos of each other.
    Names,
}

fn main() -> ExitCode {
    let cli = Cli::parse();

    let db_path = cli.db.clone().unwrap_or_else(paths::db_path);
    let store = match SqliteStore::open(&db_path) {
        Ok(store) => store,
        Err(e) => {
            console::err(&format!("could not open {}: {e}", db_path.display()));
            return ExitCode::FAILURE;
        }
    };

    match run(&cli, &db_path, store) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            console::err(&e.to_string());
            ExitCode::FAILURE
        }
    }
}

fn run(cli: &Cli, db_path: &Path, mut store: SqliteStore) -> wamt_core::Result<()> {
    match &cli.command {
        Command::Start {
            project,
            task,
            switch,
        } => {
            let defaulted = task.is_none();
            let task = task.clone().unwrap_or_else(|| "work".to_string());
            let started = store.start(project, &task, time::now_secs(), *switch)?;
            console::ok(&format!(
                "started {} / {} at {}",
                started.project.code,
                started.task.name,
                fmt_moment(started.session.start)
            ));
            if defaulted {
                console::note("no task given, using 'work'; pass a second argument to name it");
            }
        }

        Command::Stop { project, task } => {
            let stopped = store.stop(project.as_deref(), task.as_deref(), time::now_secs())?;
            console::ok(&format!(
                "stopped {} / {} after {}",
                stopped.project.code,
                stopped.task.name,
                Hour::from_secs(stopped.session.duration_secs(time::now_secs()))
            ));
        }

        Command::Now => match store.active()? {
            Some(active) => println!(
                "running: {} / {}\nstarted: {}\nelapsed: {}",
                active.project.code,
                active.task.name,
                fmt_moment(active.session.start),
                Hour::from_secs(active.session.duration_secs(time::now_secs()))
            ),
            None => println!("nothing is running"),
        },

        Command::List(ListWhat::Projects) => {
            let projects = store.projects()?;
            if projects.is_empty() {
                println!("no projects yet");
            }
            for project in projects {
                match project.description {
                    Some(text) => println!("{}  {text}", project.code),
                    None => println!("{}", project.code),
                }
            }
        }

        Command::List(ListWhat::Tasks { project }) => {
            let project = store.locate_project(project)?;
            for task in store.tasks(&project)? {
                println!("{}", task.name);
            }
        }

        Command::Report {
            kind,
            days,
            max_distance,
        } => {
            let table = match kind.unwrap_or(ReportKind::Day) {
                ReportKind::Day => hours_by_day(&store, *days)?,
                ReportKind::Weekday => hours_by_weekday(&store, *days)?,
                ReportKind::Project => hours_by_project(&store, *days)?,
                ReportKind::Task => hours_by_task(&store, *days)?,
                ReportKind::Habits => first_start_per_day(&store, *days)?,
                ReportKind::Names => suspicious_names(&store, *max_distance)?,
            };
            print!("{}", table.render());
        }

        Command::Export { days, out } => {
            let csv = sessions_csv(&store, *days)?;
            match out {
                Some(path) => {
                    std::fs::write(path, &csv).map_err(|e| {
                        wamt_core::WamtError::Input(format!("cannot write {}: {e}", path.display()))
                    })?;
                    console::note(&format!("wrote the log to {}", path.display()));
                }
                None => print!("{csv}"),
            }
        }

        Command::Plugins => {
            let dir = paths::plugins_dir();
            let plugins = plugin::discover(&dir)?;
            if plugins.is_empty() {
                println!(
                    "no plugins in {} (files named wamt-plugin-<name>)",
                    dir.display()
                );
            }
            for p in plugins {
                println!("{}\t{}", p.name, p.path.display());
            }
        }

        Command::Plugin {
            name,
            command,
            days,
        } => {
            let dir = paths::plugins_dir();
            let found = plugin::discover(&dir)?
                .into_iter()
                .find(|p| p.name == *name)
                .ok_or_else(|| {
                    wamt_core::WamtError::Input(format!(
                        "no plugin called '{name}' in {}",
                        dir.display()
                    ))
                })?;
            let response = plugin::run(
                &found,
                &Request::new(
                    command,
                    json!({ "days": days, "db": db_path.display().to_string() }),
                ),
            )?;
            print!("{}", response.into_table().render());
        }

        Command::Data(DataWhat::Path) => {
            println!("{}", paths::describe_data(db_path));
        }

        Command::Data(DataWhat::Reset { yes }) => {
            if !yes {
                return Err(wamt_core::WamtError::Input(format!(
                    "refusing to delete. Re-run with --yes. Data: {}",
                    db_path.display()
                )));
            }
            console::note(&format!("deleting rows in {}", db_path.display()));
            println!("removed {} rows", store.delete_all()?);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_db_flag_help_names_the_settings_file_first() {
        use clap::CommandFactory;
        let help = Cli::command().render_help().to_string();
        assert!(help.contains("database` key of settings.toml"), "{help}");
    }

    #[test]
    fn the_nsis_script_stays_self_relative_and_version_ordered() {
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../packaging/windows");
        let script = std::fs::read_to_string(format!("{root}/installer.nsi")).unwrap();
        let readme = std::fs::read_to_string(format!("{root}/README.md")).unwrap();
        for stale in ["REPO_ROOT", "__FILE_DIR__"] {
            assert!(!script.contains(stale), "installer.nsi mentions {stale}");
            assert!(!readme.contains(stale), "README mentions {stale}");
        }
        let product = script.find("VIProductVersion").unwrap();
        let key = script.find("VIAddVersionKey").unwrap();
        assert!(
            product < key,
            "VIProductVersion must precede VIAddVersionKey"
        );
        for line in script
            .lines()
            .filter(|l| l.trim_start().starts_with("File "))
        {
            let path = line.split('"').nth(1).unwrap();
            assert!(path.starts_with(r"..\..\"), "not script-relative: {path}");
            assert!(!path.contains('$'), "unexpanded macro in {path}");
        }
        let icon = script
            .lines()
            .find(|l| l.starts_with("!define MUI_ICON"))
            .unwrap()
            .split('"')
            .nth(1)
            .unwrap();
        assert!(
            std::path::Path::new(root)
                .join(icon.replace('\\', "/"))
                .exists()
        );
    }
}
