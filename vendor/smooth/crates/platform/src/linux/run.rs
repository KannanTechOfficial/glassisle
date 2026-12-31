//! Other programs that do something for us, such as those of PipeWire and NetworkManager.
use std::io::Write;
use std::process::{Command, Stdio};

fn command(program: &str, args: &[&str]) -> Command {
    let mut c = Command::new(program);
    // What they say has to be the same in every language.
    c.args(args).env("LC_ALL", "C.UTF-8").stdin(Stdio::null()).stderr(Stdio::null());
    c
}
/// What it says, if it was successful. Waits for it.
pub(crate) fn ask(program: &str, args: &[&str]) -> Option<String> {
    let out = command(program, args).output().ok().filter(|o| o.status.success())?;
    String::from_utf8(out.stdout).ok()
}
pub(crate) fn tell(program: &str, args: &[&str]) -> bool {
    command(program, args).stdout(Stdio::null()).status().is_ok_and(|s| s.success())
}
/// With something that nobody else may see: everybody can read the command line.
pub(crate) fn tell_secret(program: &str, args: &[&str], secret: &str) -> bool {
    let Ok(mut child) = command(program, args).stdin(Stdio::piped()).stdout(Stdio::null()).spawn() else { return false };
    if let Some(mut i) = child.stdin.take() {
        let _ = writeln!(i, "{secret}");
    }
    child.wait().is_ok_and(|s| s.success())
}
/// Calls `line` for every line it says, for as long as it runs. It ends together with this program.
pub(crate) fn follow(program: &'static str, args: &'static [&'static str], mut line: impl FnMut(&str) + Send + 'static) {
    use std::io::BufRead;
    use std::os::unix::process::CommandExt;
    std::thread::spawn(move || loop {
        let mut c = command(program, args);
        c.stdout(Stdio::piped()).process_group(0);
        // Also if this program is killed. The thread that starts it never ends before.
        unsafe {
            c.pre_exec(|| Ok(rustix::process::set_parent_process_death_signal(Some(rustix::process::Signal::TERM))?));
        }
        if let Ok(mut child) = c.spawn() {
            for l in child.stdout.take().into_iter().flat_map(|o| std::io::BufReader::new(o).lines()).map_while(Result::ok) {
                line(&l);
            }
            let _ = child.wait();
        }
        // It was started again, or is not there yet.
        std::thread::sleep(std::time::Duration::from_secs(5));
    });
}
/// Nobody waits for it, but it is not left behind as a dead one either.
pub(crate) fn start((program, args): (&str, Vec<String>)) {
    use std::os::unix::process::CommandExt;
    // As a unit of its own, as Plasma does it. Otherwise it would count as a part of the bar, with all of its memory.
    let mut c = Command::new("systemd-run");
    c.args(["--user", "--scope", "--quiet", "--collect", "--slice=app.slice", "--", program]);
    c.args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).process_group(0);
    std::thread::spawn(move || c.status());
}
/// The same as `ask`, for what is not text.
pub(crate) fn raw(program: &str, args: &[&str]) -> Option<Vec<u8>> {
    command(program, args).output().ok().filter(|o| o.status.success()).map(|o| o.stdout)
}
/// Call something on the session bus. What it answers, without its types: `a{sv}` becomes `{"key": {"type": …, "data": …}}`.
pub(crate) fn bus(to: &str, path: &str, interface: &str, member: &str, args: &[&str]) -> Option<serde_json::Value> {
    let mut all = vec!["--user", "--json=short", "--timeout=2", "call", to, path, interface, member];
    all.extend(args);
    serde_json::from_str::<serde_json::Value>(&ask("busctl", &all).filter(|a| !a.trim().is_empty())?).ok()?.get("data").cloned()
}
