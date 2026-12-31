//! Claude Code tells its status line command how much of the limits is used. Being that command is the documented way to know, and needs
//! no access to the account. The steps are those of `install.rs`.
use smooth_core::i18n::tr;
use smooth_core::store::write_atomic;
use smooth_platform::util;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub const FLAG: &str = "--claude-statusline";

type Settings = serde_json::Map<String, serde_json::Value>;

fn settings() -> PathBuf {
    let home = || PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".claude");
    std::env::var_os("CLAUDE_CONFIG_DIR").map_or_else(home, PathBuf::from).join("settings.json")
}
/// The status line the user had before, which keeps working.
fn earlier_line() -> PathBuf {
    util::data_dir().join("claude-line.txt")
}
fn told() -> PathBuf {
    util::data_dir().join("claude.json")
}
fn read() -> Result<Settings, String> {
    let p = settings();
    match std::fs::read_to_string(&p) {
        Ok(t) if t.trim().is_empty() => Ok(Default::default()),
        Ok(t) => match serde_json::from_str(&t) {
            Ok(serde_json::Value::Object(m)) => Ok(m),
            // Better not to touch a file we do not understand.
            _ => Err(format!("{}: {}", tr("This file cannot be read"), p.display())),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Default::default()),
        Err(e) => Err(e.to_string()),
    }
}
fn write(m: Settings) -> Result<(), String> {
    let text = serde_json::to_string_pretty(&serde_json::Value::Object(m)).map_err(|e| e.to_string())?;
    write_atomic(&settings(), (text + "\n").as_bytes()).map_err(|e| e.to_string())
}
fn line_of(m: &Settings) -> Option<&str> {
    m.get("statusLine")?.get("command")?.as_str()
}
pub fn ready() -> bool {
    read().is_ok_and(|m| line_of(&m).and_then(|l| l.split_once(FLAG)).is_some_and(|l| Path::new(l.0.trim().trim_matches('"')).is_file()))
}
/// Called only when the user asks for it.
pub fn setup() -> Result<(), String> {
    let mut m = read()?;
    let p = settings();
    if !p.parent().is_some_and(Path::is_dir) {
        return Err(tr("Claude Code was not found on this computer").into());
    }
    match line_of(&m) {
        Some(c) if c.contains(FLAG) => {}
        Some(c) => write_atomic(&earlier_line(), c.as_bytes()).map_err(|e| e.to_string())?,
        None => drop(std::fs::remove_file(earlier_line())),
    }
    let copy = p.with_extension("json.before-smooth");
    if p.exists() && !copy.exists() {
        std::fs::copy(&p, &copy).map_err(|e| e.to_string())?;
    }
    let program = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut line = m.get("statusLine").and_then(|l| l.as_object()).cloned().unwrap_or_default();
    line.insert("type".into(), "command".into());
    line.insert("command".into(), format!("\"{}\" {FLAG}", program.display()).into());
    m.insert("statusLine".into(), line.into());
    write(m)
}
/// Give the user their own status line back, and forget what Claude Code told.
pub fn undo() -> Result<(), String> {
    let _ = std::fs::remove_file(told());
    let mut m = read()?;
    if !line_of(&m).is_some_and(|c| c.contains(FLAG)) {
        return Ok(());
    }
    match std::fs::read_to_string(earlier_line()) {
        Ok(c) => m["statusLine"]["command"] = c.into(),
        Err(_) => drop(m.remove("statusLine")),
    }
    write(m)
}
/// The status line itself: remember the limits, then print what the user's own line prints.
pub fn line() {
    let mut json = String::new();
    let _ = std::io::stdin().read_to_string(&mut json);
    let plan = smooth_core::usage::claude(&json, util::now());
    if plan.is_some() {
        let _ = write_atomic(&told(), json.as_bytes());
    }
    if let Ok(own) = std::fs::read_to_string(earlier_line()) {
        if let Ok(mut p) = Command::new("sh").arg("-c").arg(own).stdin(Stdio::piped()).spawn() {
            if let Some(mut i) = p.stdin.take() {
                let _ = i.write_all(json.as_bytes());
            }
            let _ = p.wait();
            return;
        }
    }
    let v: serde_json::Value = serde_json::from_str(&json).unwrap_or_default();
    let ai = smooth_core::config::Config::load(&util::data_dir().join("config.toml")).ai;
    let left = if ai.count == smooth_core::config::Count::Left { " left" } else { "" };
    let mut out = v.pointer("/model/display_name").and_then(|m| m.as_str()).unwrap_or("Claude").to_string();
    for w in plan.iter().flat_map(|p| &p.windows) {
        out += &format!(" · {} {:.0}%{left}", if w.length < 86400 { "5h" } else { "7d" }, ai.shown(w.used / 100.0) * 100.0);
    }
    println!("{out}");
}
