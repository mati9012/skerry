use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{Value, json};

use crate::post;

const PATIENCE: Duration = Duration::from_secs(60);
const LINE: usize = 56;
const LINES: usize = 6;
const NEEDS_ANSWERS: [&str; 2] = ["AskUserQuestion", "ExitPlanMode"];

pub struct Request {
    pub id: u64,
    pub tool: String,
    pub project: String,
    pub detail: Option<Vec<String>>,
    stream: UnixStream,
}

impl Request {
    pub fn answer(mut self, allow: Option<bool>) {
        let word = match allow {
            Some(true) => "allow\n",
            Some(false) => "deny\n",
            None => "later\n",
        };
        let _ = self.stream.write_all(word.as_bytes());
        let _ = self.stream.shutdown(std::net::Shutdown::Both);
    }
}

fn home() -> PathBuf {
    std::env::home_dir().unwrap_or_default()
}

fn socket() -> PathBuf {
    home().join("Library/Application Support/Skerry/claude/socket")
}

pub fn hook() {
    let mut input = String::new();
    let sent = std::io::stdin()
        .read_to_string(&mut input)
        .ok()
        .and_then(|_| serde_json::from_str::<Value>(&input).ok())
        .filter(|request| {
            !NEEDS_ANSWERS.contains(&request["tool_name"].as_str().unwrap_or_default())
        });
    if let Some(behavior) = sent.and_then(|request| ask(&socket(), &request)) {
        println!(
            "{}",
            json!({"hookSpecificOutput": {"hookEventName": "PermissionRequest", "decision": {"behavior": behavior}}})
        );
    }
}

fn ask(socket: &Path, request: &Value) -> Option<String> {
    let mut stream = UnixStream::connect(socket).ok()?;
    stream.set_read_timeout(Some(PATIENCE)).ok()?;
    writeln!(stream, "{request}").ok()?;
    let mut answer = String::new();
    BufReader::new(stream).read_line(&mut answer).ok()?;
    ["allow", "deny"]
        .contains(&answer.trim())
        .then(|| answer.trim().into())
}

pub fn listen() {
    let socket = socket();
    let Some(folder) = socket.parent() else {
        return;
    };
    let private = std::fs::Permissions::from_mode(0o700);
    if std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(folder)
        .is_err()
        || std::fs::set_permissions(folder, private).is_err()
    {
        return;
    }
    let _ = std::fs::remove_file(&socket);
    let Ok(listener) = UnixListener::bind(&socket) else {
        return;
    };
    std::thread::spawn(move || {
        for (id, stream) in listener.incoming().flatten().enumerate() {
            std::thread::spawn(move || serve(id as u64, stream));
        }
    });
}

fn serve(id: u64, stream: UnixStream) {
    let Ok(copy) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(copy);
    let mut line = String::new();
    if reader.read_line(&mut line).is_err() {
        return;
    }
    let Ok(request) = serde_json::from_str::<Value>(&line) else {
        return;
    };
    let folder = request["cwd"].as_str().unwrap_or_default();
    let request = Request {
        id,
        tool: request["tool_name"].as_str().unwrap_or_default().into(),
        project: Path::new(folder)
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into(),
        detail: describe(&request),
        stream,
    };
    post(move |ui| ui.claude_asks(request));
    let mut rest = [0];
    while matches!(reader.read(&mut rest), Err(error) if error.kind() == ErrorKind::Interrupted) {}
    post(move |ui| ui.claude_gone(id));
}

fn describe(request: &Value) -> Option<Vec<String>> {
    let input = &request["tool_input"];
    let part = |key: &str| input[key].as_str().unwrap_or_default();
    let text = match (request["tool_name"].as_str()?, input["file_path"].as_str()) {
        ("Edit", Some(path)) => {
            let all = if input["replace_all"] == true {
                " (replace_all)"
            } else {
                ""
            };
            format!(
                "{path}{all}\n− {}\n+ {}",
                part("old_string"),
                part("new_string")
            )
        }
        ("Write", Some(path)) => format!("{path}\n+ {}", part("content")),
        ("Bash", _) if input["dangerouslyDisableSandbox"] != true => {
            input["command"].as_str()?.into()
        }
        _ => serde_json::to_string(input).ok()?,
    };
    wrap(&text)
}

fn wrap(text: &str) -> Option<Vec<String>> {
    let hidden = |letter: char| {
        (letter.is_control() && letter != '\n')
            || matches!(letter, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}')
    };
    if text.contains(hidden) {
        return None;
    }
    let mut lines = Vec::new();
    for line in text.trim_end().split('\n') {
        let letters: Vec<char> = line.chars().collect();
        if letters.is_empty() {
            lines.push(String::new());
        }
        lines.extend(
            letters
                .chunks(LINE)
                .map(|chunk| chunk.iter().collect::<String>()),
        );
    }
    (lines.len() <= LINES).then_some(lines)
}

fn settings_file() -> PathBuf {
    let file = home().join(".claude/settings.json");
    file.canonicalize().unwrap_or(file)
}

fn ours(entry: &Value) -> bool {
    entry["hooks"].as_array().is_some_and(|hooks| {
        hooks.iter().any(|hook| {
            hook["command"]
                .as_str()
                .is_some_and(|command| command.ends_with("/skerry' claude-hook"))
        })
    })
}

pub fn connected() -> bool {
    std::fs::read_to_string(settings_file())
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .is_some_and(|settings| {
            settings["hooks"]["PermissionRequest"]
                .as_array()
                .is_some_and(|entries| entries.iter().any(ours))
        })
}

fn rewire(mut settings: Value, program: Option<&str>) -> Option<Value> {
    let hooks = settings
        .as_object_mut()?
        .entry("hooks")
        .or_insert_with(|| json!({}));
    let entries = hooks
        .as_object_mut()?
        .entry("PermissionRequest")
        .or_insert_with(|| json!([]));
    let entries = entries.as_array_mut()?;
    entries.retain(|entry| !ours(entry));
    if let Some(program) = program {
        let command = format!("'{}' claude-hook", program.replace('\'', r"'\''"));
        entries.push(json!({"matcher": "*", "hooks": [{"type": "command", "command": command, "timeout": 90}]}));
    }
    if entries.is_empty() {
        hooks.as_object_mut()?.remove("PermissionRequest");
    }
    Some(settings)
}

pub fn connect(on: bool) -> bool {
    let file = settings_file();
    let old = match std::fs::read_to_string(&file) {
        Ok(text) => text,
        Err(error) if error.kind() == ErrorKind::NotFound => "{}".into(),
        Err(_) => return false,
    };
    let program = std::env::current_exe().ok();
    let program = program
        .as_ref()
        .and_then(|path| path.to_str())
        .filter(|_| on);
    let Some(new) = serde_json::from_str(&old)
        .ok()
        .and_then(|settings| rewire(settings, program))
    else {
        return false;
    };
    let Ok(text) = serde_json::to_string_pretty(&new) else {
        return false;
    };
    let draft = file.with_extension("json.skerry-new");
    let kept = !file.exists()
        || (std::fs::copy(&file, file.with_extension("json.skerry-backup")).is_ok()
            && std::fs::copy(&file, &draft).is_ok());
    kept && std::fs::write(&draft, text + "\n").is_ok() && std::fs::rename(draft, file).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_or_hidden_text_is_never_shown_as_complete() {
        assert_eq!(wrap("ls\npwd").unwrap(), ["ls", "pwd"]);
        assert_eq!(wrap(&"a".repeat(LINE + 1)).unwrap().len(), 2);
        assert_eq!(wrap(&"a".repeat(LINE * LINES + 1)), None);
        assert_eq!(wrap("ls \u{202e}fr- mr"), None);
        assert_eq!(wrap("ls\u{1b}[2K"), None);
    }

    #[test]
    fn leaving_the_sandbox_is_shown() {
        let request = |input: Value| {
            describe(&json!({"tool_name": "Bash", "tool_input": input}))
                .unwrap()
                .concat()
        };
        assert_eq!(request(json!({"command": "ls"})), "ls");
        assert!(
            request(json!({"command": "ls", "dangerouslyDisableSandbox": true}))
                .contains("Sandbox")
        );
    }

    #[test]
    fn edits_show_what_changes_or_cannot_be_allowed() {
        let edit = |new: &str| {
            describe(
                &json!({"tool_name": "Edit", "tool_input": {"file_path": "/a", "old_string": "x", "new_string": new}}),
            )
        };
        assert_eq!(edit("y").unwrap(), ["/a", "− x", "+ y"]);
        assert_eq!(edit(&"y\n".repeat(20)), None);
    }

    #[test]
    fn connecting_keeps_other_hooks_and_can_be_undone() {
        let before = json!({"model": "opus", "hooks": {"Stop": [1], "PermissionRequest": [{"matcher": "Bash", "hooks": []}]}});
        let on = rewire(
            before.clone(),
            Some("/Apps/Skerry.app/Contents/MacOS/skerry"),
        )
        .unwrap();
        assert_eq!(
            on["hooks"]["PermissionRequest"].as_array().unwrap().len(),
            2
        );
        assert_eq!(
            rewire(on.clone(), Some("/Apps/Skerry.app/Contents/MacOS/skerry")).unwrap(),
            on
        );
        assert_eq!(rewire(on, None).unwrap(), before);
        assert_eq!(rewire(json!([]), None), None);
    }

    #[test]
    fn no_answer_means_no_decision() {
        assert_eq!(ask(Path::new("/nonexistent/socket"), &json!({})), None);
    }
}
