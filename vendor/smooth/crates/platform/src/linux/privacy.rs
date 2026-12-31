#[derive(Clone, Debug, PartialEq, Default)]
pub struct InUse {
    /// Program paths or app ids.
    pub microphone: Vec<String>,
    pub camera: Vec<String>,
}

/// Programs that only pass on or show what others record.
const BETWEEN: [&str; 8] = ["easyeffects", "pavucontrol", "plasmashell", "wireplumber", "pipewire", "glassisle", "smooth-linux", "parec"];

/// Programs that record from a microphone, and those that have a camera open.
pub fn now() -> InUse {
    let heard = super::audio::list("source-outputs");
    let mics = if heard.is_empty() { vec![] } else { super::audio::list("sources") };
    let mic = |n: &serde_json::Value| mics.iter().any(|m| m["index"] == *n && m["monitor_of_sink"].is_null() && !m["name"].as_str().unwrap_or_default().ends_with(".monitor"));
    let mut out = InUse::default();
    for o in heard {
        let p = &o["properties"];
        let name = [&p["application.process.binary"], &p["application.name"]].iter().find_map(|v| v.as_str()).unwrap_or_default().to_string();
        let between = p["media.role"] == "DSP" || p["media.name"] == "Peak detect" || BETWEEN.iter().any(|b| name.to_lowercase().contains(b));
        if !name.is_empty() && !between && o["corked"] != true && mic(&o["source"]) && !out.microphone.contains(&name) {
            out.microphone.push(name);
        }
    }
    // The usual driver counts who has one open. Only then it is worth looking at what every program has open.
    let idle = std::fs::read_to_string("/sys/module/uvcvideo/refcnt").is_ok_and(|n| n.trim() == "0");
    let usual = |e: &std::fs::DirEntry| std::fs::read_link(e.path().join("device/driver")).is_ok_and(|d| d.ends_with("uvcvideo"));
    let cameras = std::fs::read_dir("/sys/class/video4linux").into_iter().flatten().flatten().any(|e| !(idle && usual(&e)));
    for p in std::fs::read_dir("/proc").into_iter().flatten().flatten().filter(|_| cameras) {
        let Some(pid) = p.file_name().to_str().and_then(|n| n.parse::<u32>().ok()) else { continue };
        let open = std::fs::read_dir(p.path().join("fd")).into_iter().flatten().flatten().any(|f| std::fs::read_link(f.path()).is_ok_and(|l| l.to_string_lossy().starts_with("/dev/video")));
        if open {
            let name = super::procs::path(pid).rsplit('/').next().unwrap_or_default().to_string();
            if !name.is_empty() && !BETWEEN.contains(&name.as_str()) && !out.camera.contains(&name) {
                out.camera.push(name);
            }
        }
    }
    out
}
/// Tells of every change.
pub fn watch(post: crate::Post<InUse>) {
    std::thread::spawn(move || {
        let mut said = InUse::default();
        loop {
            let v = now();
            if v != said {
                said = v.clone();
                post(v);
            }
            std::thread::sleep(std::time::Duration::from_secs(3));
        }
    });
}
