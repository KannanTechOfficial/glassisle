#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub name: String,
    pub path: String,
    pub folder: bool,
}

/// Files and folders at home whose name has every word of it, best first.
pub fn search(query: &str, max: usize) -> Vec<Hit> {
    let words: Vec<String> = query.to_lowercase().split_whitespace().map(|w| w.chars().filter(|c| c.is_alphanumeric() || "._-+".contains(*c)).collect::<String>()).filter(|w| !w.is_empty()).collect();
    let Some(home) = std::env::var("HOME").ok().filter(|h| !h.is_empty() && !words.is_empty()) else { return vec![] };
    let asked = words.iter().map(|w| format!("filename:\"{w}\"")).collect::<Vec<_>>().join(" ");
    // What Plasma has written down about them; without that, the folders themselves.
    let found: Vec<String> = match super::run::ask("baloosearch6", &["-l", "400", "-d", &home, &asked]) {
        Some(s) if s.lines().any(|l| l.starts_with('/')) => s.lines().filter(|l| l.starts_with('/')).map(String::from).collect(),
        _ => walk(&home, &words),
    };
    let mut all: Vec<(i32, Hit)> = found.into_iter().filter_map(|p| rank(&home, &words, p)).collect();
    all.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.path.cmp(&b.1.path)));
    let looked = all.into_iter().filter(|h| std::path::Path::new(&h.1.path).exists());
    looked.take(max).map(|(_, h)| Hit { folder: std::path::Path::new(&h.path).is_dir(), ..h }).collect()
}
/// What programs make for themselves, and nobody looks for.
const OF_NO_USE: [&str; 9] = ["node_modules", "target", "build", "__pycache__", "site-packages", "venv", "vendor", "intermediates", "dist"];
/// The lower, the better. `None`: not what was meant.
fn rank(home: &str, words: &[String], path: String) -> Option<(i32, Hit)> {
    let name = path.rsplit('/').next()?.to_string();
    let small = name.to_lowercase();
    let inner = path.strip_prefix(home)?;
    if !words.iter().all(|w| small.contains(w)) || inner.contains("/.") {
        return None;
    }
    let deep = inner.matches('/').count() as i32;
    let made = inner.split('/').any(|d| OF_NO_USE.contains(&d)) as i32;
    let first = !small.starts_with(&words[0]) as i32;
    let exact = !(small == words[0] || small.rsplit_once('.').is_some_and(|s| s.0 == words.join(" "))) as i32;
    Some((made * 1000 + exact * 100 + first * 50 + deep, Hit { name, path, folder: false }))
}
fn walk(home: &str, words: &[String]) -> Vec<String> {
    let end = std::time::Instant::now() + std::time::Duration::from_millis(900);
    let (mut next, mut out) = (std::collections::VecDeque::from([std::path::PathBuf::from(home)]), vec![]);
    while let Some(d) = next.pop_front().filter(|_| out.len() < 200 && std::time::Instant::now() < end) {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().to_lowercase();
            if name.starts_with('.') || OF_NO_USE.contains(&name.as_str()) {
                continue;
            }
            if words.iter().all(|w| name.contains(w)) {
                out.push(e.path().to_string_lossy().into_owned());
            }
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                next.push_back(e.path());
            }
        }
    }
    out
}
#[test]
fn what_somebody_made_comes_first() {
    let r = |p: &str| rank("/home/a", &["report".into()], p.into()).map(|r| r.0);
    assert!(r("/home/a/Documents/report.pdf") < r("/home/a/Documents/my report.pdf"));
    assert!(r("/home/a/x/y/report 2.pdf") < r("/home/a/code/node_modules/report"));
    assert_eq!(r("/home/a/.cache/report"), None);
    assert_eq!(r("/home/a/report/other.txt"), None);
}
/// The path in an address, with `%20` and the like as they are meant.
pub(crate) fn decoded(s: &str) -> String {
    let b = s.as_bytes();
    let (mut out, mut i) = (vec![], 0);
    while i < b.len() {
        let hex = (b[i] == b'%').then(|| s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())).flatten();
        out.push(hex.unwrap_or(b[i]));
        i += if hex.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}
/// A path as it is written in an address.
pub(crate) fn encoded(path: &str) -> String {
    let plain = |b: u8| b.is_ascii_alphanumeric() || b"/-_.~".contains(&b);
    path.bytes().map(|b| if plain(b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}
#[test]
fn there_and_back() {
    let p = "/home/a b/ü%20.png";
    assert_eq!(decoded(&encoded(p)), p);
}
