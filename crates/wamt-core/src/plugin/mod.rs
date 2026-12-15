//! Subprocess plugins: discovery + the JSON handshake.
//!
//! Plugins live in `<data dir>/plugins/` and must be named
//! `wamt-plugin-<something>`. That naming rule is the whole registration
//! system: drop a file in, it shows up in `wamt plugins`.

pub mod protocol;

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::{Result, WamtError};
pub use protocol::{Request, Response};

pub const PREFIX: &str = "wamt-plugin-";

#[derive(Clone, Debug)]
pub struct Plugin {
    pub name: String,
    pub path: PathBuf,
}

fn is_executable(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        match fs::metadata(path) {
            Ok(meta) => meta.permissions().mode() & 0o111 != 0,
            Err(_) => false,
        }
    }
    #[cfg(not(unix))]
    {
        path.extension()
            .map(|e| e == "exe" || e == "bat" || e == "cmd")
            .unwrap_or(false)
    }
}

/// Never fails when the directory is missing: no plugins directory simply
/// means no plugins.
pub fn discover(dir: &Path) -> Result<Vec<Plugin>> {
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut found = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let Some(file_name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if !file_name.starts_with(PREFIX) || !path.is_file() || !is_executable(&path) {
            continue;
        }
        let mut name = file_name[PREFIX.len()..].to_string();
        // "wamt-plugin-top-project.py" is easier to type as `wamt plugin top-project`.
        for ext in [".py", ".sh", ".rb", ".exe"] {
            if name.ends_with(ext) {
                name.truncate(name.len() - ext.len());
                break;
            }
        }
        found.push(Plugin { name, path });
    }
    found.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(found)
}

/// Spawns the plugin, feeds it `request`, and reads its answer.
pub fn run(plugin: &Plugin, request: &Request) -> Result<Response> {
    let mut child = Command::new(&plugin.path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| WamtError::Plugin {
            name: plugin.name.clone(),
            reason: format!("could not start {}: {e}", plugin.path.display()),
        })?;

    // The braces matter: stdin must be closed before we wait, otherwise a
    // plugin that reads to end-of-input would wait for us forever.
    {
        let stdin = child.stdin.as_mut().ok_or_else(|| WamtError::Plugin {
            name: plugin.name.clone(),
            reason: "no stdin".to_string(),
        })?;
        serde_json::to_writer(&mut *stdin, request)?;
        stdin.flush()?;
    }

    let output = child.wait_with_output()?;
    if !output.status.success() {
        let reason = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(WamtError::Plugin {
            name: plugin.name.clone(),
            reason: if reason.is_empty() {
                format!("exited with {}", output.status)
            } else {
                reason
            },
        });
    }

    Ok(serde_json::from_slice(&output.stdout)?)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn a_script_on_disk_becomes_a_report() {
        let dir = std::env::temp_dir().join(format!("wamt-plugin-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join(format!("{PREFIX}answer"));
        fs::write(
            &path,
            r#"#!/bin/sh
cat > /dev/null
printf '{"title":"from plugin","columns":["a"],"rows":[["42"]]}'
"#,
        )
        .unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();

        let plugins = discover(&dir).unwrap();
        assert_eq!(plugins.len(), 1);
        assert_eq!(plugins[0].name, "answer");

        let response = run(&plugins[0], &Request::new("report", serde_json::json!({}))).unwrap();
        assert_eq!(response.title, "from plugin");
        assert_eq!(response.rows, vec![vec!["42".to_string()]]);

        fs::remove_dir_all(&dir).ok();
    }

    /// The file on disk keeps its script extension, but you should not have to
    /// type it. A file that is not executable is not a plugin.
    #[test]
    fn extensions_are_stripped_and_non_executables_are_ignored() {
        let dir = std::env::temp_dir().join(format!("wamt-plugin-ext-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();

        let script = dir.join(format!("{PREFIX}top-project.py"));
        fs::write(&script, "#!/bin/sh\nexit 0\n").unwrap();
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();

        // same name, but we never made it executable
        fs::write(dir.join(format!("{PREFIX}not-a-plugin")), "#!/bin/sh\n").unwrap();

        let plugins = discover(&dir).unwrap();
        assert_eq!(
            plugins.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(),
            ["top-project"]
        );

        fs::remove_dir_all(&dir).ok();
    }
}
