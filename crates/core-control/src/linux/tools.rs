// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! Programs, the buses and the settings files of Plasma.

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use serde_json::Value;

/// Runs a program and gives what it says. What went wrong is its last line.
pub fn ask(program: &str, args: &[&str]) -> Result<String, String> {
    with_input(program, args, None)
}

/// The same; `input` is for what nobody else may see, since everybody can read
/// a command line.
pub fn with_input(program: &str, args: &[&str], input: Option<&str>) -> Result<String, String> {
    // The password of the system may be asked for.
    let mut child = Command::new("timeout")
        .args(["--foreground", "90", program])
        .args(args)
        .env("LC_ALL", "C.UTF-8")
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("{program}: {error}"))?;
    if let (Some(text), Some(mut to)) = (input, child.stdin.take()) {
        let _ = writeln!(to, "{text}");
    }
    let out = child
        .wait_with_output()
        .map_err(|error| format!("{program}: {error}"))?;
    if out.status.success() {
        return Ok(String::from_utf8_lossy(&out.stdout).into_owned());
    }
    match out.status.code() {
        Some(124) => return Err(format!("{program} did not answer")),
        Some(126 | 127) if program == "pkexec" => {
            return Err("That needs your password".to_owned());
        }
        Some(127) => return Err(format!("{program} is not installed")),
        _ => {}
    }
    let said = [&out.stderr, &out.stdout].map(|text| String::from_utf8_lossy(text).into_owned());
    let last = said
        .iter()
        .find_map(|text| text.lines().rev().find(|line| !line.trim().is_empty()));
    Err(last.unwrap_or("That did not work").trim().to_owned())
}

pub fn has(program: &str) -> bool {
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path)
        .chain(["/usr/sbin".into(), "/sbin".into()])
        .any(|dir: PathBuf| dir.join(program).is_file())
}

#[derive(Clone, Copy)]
pub enum Bus {
    System,
    User,
}

/// A service on a bus, one of its objects, and an interface of that.
#[derive(Clone, Copy)]
pub struct Object<'a>(pub Bus, pub &'a str, pub &'a str, pub &'a str);

impl Object<'_> {
    fn bus(&self) -> &'static str {
        match self.0 {
            Bus::System => "--system",
            Bus::User => "--user",
        }
    }
    /// `args`: the signature first, as `busctl` has it.
    pub fn call(&self, method: &str, args: &[&str]) -> Result<Value, String> {
        let mut all = vec![
            self.bus(),
            "--json=short",
            "call",
            "--",
            self.1,
            self.2,
            self.3,
            method,
        ];
        all.extend(args);
        let said = ask("busctl", &all)?;
        Ok(serde_json::from_str::<Value>(&said)
            .ok()
            .and_then(|mut v| v.get_mut("data").map(Value::take))
            .unwrap_or_default())
    }
    pub fn get(&self, property: &str) -> Option<Value> {
        let all = [
            self.bus(),
            "--json=short",
            "get-property",
            self.1,
            self.2,
            self.3,
            property,
        ];
        let said = ask("busctl", &all).ok()?;
        serde_json::from_str::<Value>(&said)
            .ok()?
            .get_mut("data")
            .map(Value::take)
    }
    pub fn text(&self, property: &str) -> String {
        self.get(property)
            .and_then(|v| v.as_str().map(str::to_owned))
            .unwrap_or_default()
    }
    pub fn is(&self, property: &str) -> bool {
        self.get(property).and_then(|v| v.as_bool()) == Some(true)
    }
    pub fn set(&self, property: &str, kind: &str, value: &str) -> Result<(), String> {
        let all = [
            self.bus(),
            "set-property",
            "--",
            self.1,
            self.2,
            self.3,
            property,
            kind,
            value,
        ];
        ask("busctl", &all).map(drop)
    }
}

pub fn home() -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").unwrap_or_default())
}
fn config() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map_or_else(|| home().join(".config"), PathBuf::from)
}

/// A settings file of Plasma, and one of its groups.
#[derive(Clone, Copy)]
pub struct Settings<'a>(pub &'a str, pub &'a [&'a str]);

impl Settings<'_> {
    pub fn get(&self, key: &str) -> Option<String> {
        value_in(
            &std::fs::read_to_string(config().join(self.0)).ok()?,
            self.1,
            key,
        )
    }
    pub fn or(&self, key: &str, usual: &str) -> String {
        self.get(key).unwrap_or_else(|| usual.to_owned())
    }
    pub fn is(&self, key: &str, usual: bool) -> bool {
        self.get(key).map_or(usual, |v| v == "true" || v == "1")
    }
    pub fn number(&self, key: &str, usual: f64) -> f64 {
        self.get(key).and_then(|v| v.parse().ok()).unwrap_or(usual)
    }
    pub fn set(&self, key: &str, value: &str) -> Result<(), String> {
        self.write(key, &["--", value])
    }
    pub fn remove(&self, key: &str) -> Result<(), String> {
        self.write(key, &["--delete"])
    }
    fn write(&self, key: &str, what: &[&str]) -> Result<(), String> {
        let mut all = vec!["--notify", "--file", self.0];
        for group in self.1 {
            all.extend(["--group", group]);
        }
        all.extend(["--key", key]);
        all.extend(what);
        ask("kwriteconfig6", &all).map(drop)
    }
}

/// `[a][b]` is the group `b` in `a`.
fn value_in(text: &str, groups: &[&str], key: &str) -> Option<String> {
    let wanted: String = groups.iter().map(|group| format!("[{group}]")).collect();
    let mut here = false;
    let mut found = None;
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            here = line.trim_end_matches("[$i]") == wanted;
        } else if here
            && let Some((name, value)) = line.split_once('=')
            // `Name[ta]` is a translation, `Key[$e]` has a mark of KDE.
            && name
                .strip_prefix(key)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with("[$"))
        {
            found = Some(value.to_owned());
        }
    }
    found
}

/// KWin reads its settings again.
pub fn tell_kwin() {
    let _ = Object(Bus::User, "org.kde.KWin", "/KWin", "org.kde.KWin").call("reconfigure", &[]);
}

/// What stands in a `.desktop` or `.theme` file.
pub fn entry(text: &str, group: &str, key: &str) -> Option<String> {
    value_in(text, &[group], key)
}

/// The folders with the data of programs, that of the user first.
pub fn data_dirs() -> Vec<PathBuf> {
    let own = std::env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map_or_else(|| home().join(".local/share"), PathBuf::from);
    let more = std::env::var("XDG_DATA_DIRS")
        .ok()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".to_owned());
    let mut all = vec![own, home().join(".local/share/flatpak/exports/share")];
    all.extend(more.split(':').map(PathBuf::from));
    all.extend(["/var/lib/flatpak/exports/share", "/var/lib/snapd/desktop"].map(PathBuf::from));
    let mut seen = std::collections::HashSet::new();
    all.retain(|dir| seen.insert(dir.clone()));
    all
}

/// Minutes to choose from, as seconds; -1 is never.
pub fn spans() -> [(&'static str, &'static str); 11] {
    [
        ("60", "1 minute"),
        ("120", "2 minutes"),
        ("300", "5 minutes"),
        ("600", "10 minutes"),
        ("900", "15 minutes"),
        ("1200", "20 minutes"),
        ("1800", "30 minutes"),
        ("2700", "45 minutes"),
        ("3600", "1 hour"),
        ("7200", "2 hours"),
        ("-1", "Never"),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_found_in_their_group() {
        let text = "[A]\nx=1\nName[de]=Eins\n[A][B]\nx=2\nlast[$e]=3\n";
        assert_eq!(value_in(text, &["A"], "x").as_deref(), Some("1"));
        assert_eq!(value_in(text, &["A", "B"], "x").as_deref(), Some("2"));
        assert_eq!(value_in(text, &["A", "B"], "last").as_deref(), Some("3"));
        assert_eq!(value_in(text, &["B"], "x"), None);
    }

    #[test]
    fn what_went_wrong_is_told() {
        assert_eq!(ask("sh", &["-c", "echo no >&2; exit 3"]), Err("no".into()));
        assert_eq!(ask("sh", &["-c", "echo yes"]), Ok("yes\n".into()));
        assert_eq!(
            with_input("cat", &[], Some("secret")),
            Ok("secret\n".into())
        );
    }
}
