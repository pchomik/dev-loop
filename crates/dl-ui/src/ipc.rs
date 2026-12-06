use serde::Deserialize;
use serde_json::{Value, json};
use std::ffi::CString;
use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use std::{env, io};

/// One task as dl-serve returns it from `list`.
#[derive(Deserialize, Clone, Debug)]
pub struct Task {
    pub id: String,
    pub path: String,
    pub issue: Option<String>,
    pub source: Option<String>,
    pub request: String,
    pub short_description: Option<String>,
    pub status: String,
    pub loop_name: String,
    pub step: String,
    pub iteration: i64,
    pub cost: f64,
    pub run_secs: i64,
    pub worktree: Option<String>,
    pub review_note: Option<String>,
    pub message: Option<String>,
}

impl Task {
    /// Last path segment, shown as the project name.
    pub fn project(&self) -> &str {
        Path::new(&self.path)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(&self.path)
    }
}

pub fn user_home() -> PathBuf {
    PathBuf::from(env::var("HOME").unwrap_or_else(|_| ".".into()))
}

/// Expands a leading `~/` to the home directory.
pub fn expand_home(path: &str) -> PathBuf {
    match path.strip_prefix("~/") {
        Some(rest) => user_home().join(rest),
        None => PathBuf::from(path),
    }
}

/// Runs blocking pipe I/O on its own thread, so the UI never waits on dl-serve.
pub fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> iced::Task<T> {
    iced::Task::future(async move {
        let (tx, rx) = iced::futures::channel::oneshot::channel();
        std::thread::spawn(move || {
            let _ = tx.send(f());
        });
        rx.await.expect("ipc thread ended without a result")
    })
}

pub fn list() -> Result<Vec<Task>, String> {
    serde_json::from_value(send(json!({ "cmd": "list", "id": "" }))?).map_err(|e| e.to_string())
}

/// Creates a task. Same arguments as `dl create`. Returns the new task ID.
pub fn create(
    path: &str,
    create_worktree: bool,
    source: Option<&str>,
    issue: Option<&str>,
    request: &str,
) -> Result<String, String> {
    let dir = expand_home(path);
    let dir = fs::canonicalize(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let data = send(json!({
        "cmd": "create", "path": dir.to_string_lossy(), "create_worktree": create_worktree,
        "source": source, "issue": issue, "request": request
    }))?;
    Ok(data["id"].as_str().unwrap_or_default().to_string())
}

/// Sends one request to dl-serve and returns its `data`. Same protocol as the `dl` client.
pub fn send(mut req: Value) -> Result<Value, String> {
    let pipe = user_home().join(".local/share/dev-loop/ctl.fifo");
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let reply = env::temp_dir().join(format!("dl-ui-{}-{nanos}.fifo", std::process::id()));
    mkfifo(&reply)?;
    let res = exchange(&pipe, &reply, &mut req);
    let _ = fs::remove_file(&reply);
    let resp = res?;
    if resp["ok"].as_bool() == Some(true) {
        Ok(resp["data"].clone())
    } else {
        Err(resp["error"]
            .as_str()
            .unwrap_or("request failed")
            .to_string())
    }
}

fn exchange(pipe: &Path, reply: &Path, req: &mut Value) -> Result<Value, String> {
    // Open the reply FIFO read-write so the daemon's open for writing never blocks.
    let reader = OpenOptions::new()
        .read(true)
        .write(true)
        .open(reply)
        .map_err(|e| e.to_string())?;
    req["reply"] = json!(reply.to_string_lossy());
    let mut w = OpenOptions::new()
        .write(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(pipe)
        .map_err(|e| format!("dl-serve is not running ({}): {e}", pipe.display()))?;
    writeln!(w, "{req}").map_err(|e| e.to_string())?;
    let mut line = String::new();
    BufReader::new(reader)
        .read_line(&mut line)
        .map_err(|e| e.to_string())?;
    serde_json::from_str(&line).map_err(|e| format!("bad reply: {e}"))
}

fn mkfifo(path: &Path) -> Result<(), String> {
    let c = CString::new(path.as_os_str().as_bytes()).map_err(|e| e.to_string())?;
    if unsafe { libc::mkfifo(c.as_ptr(), 0o600) } != 0 {
        return Err(io::Error::last_os_error().to_string());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn task_parses_list_row_from_dl_serve() {
        let row = json!({
            "id": "1", "path": "/src/my-app", "issue": null, "source": null, "request": "Add CSV",
            "short_description": null, "status": "waiting_review", "loop_name": "definition",
            "step": "user-review", "iteration": 1, "loop_elapsed": 0, "cost": 0.5, "worktree": null,
            "review_note": null, "message": "Waiting for review", "created_at": 1, "run_secs": 90, "key": "1"
        });
        let t: Task = serde_json::from_value(row).unwrap();
        assert_eq!(t.project(), "my-app");
        assert_eq!(t.status, "waiting_review");
        assert_eq!(t.run_secs, 90);
    }

    #[test]
    fn expand_home_replaces_tilde_prefix_only() {
        assert_eq!(expand_home("/abs/x"), PathBuf::from("/abs/x"));
        assert_eq!(expand_home("~/w/p"), user_home().join("w/p"));
    }
}
