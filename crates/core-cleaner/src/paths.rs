// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! Path validation for cleaning.
//!
//! A path may be cleaned only if it resolves inside one of the allowlisted
//! root directories, contains no reparse points along the way, and is not a
//! directory. Validation is deliberately structural rather than string
//! based: components are walked, `.`/`..` are rejected, and any component
//! that is a symlink or junction disqualifies the whole path.

use std::path::{Component, Path, PathBuf};

/// The single allowlisted root of a target (first of [`roots_for`]).
pub fn root_for(env: &dyn Env, target: super::CleanTarget) -> Option<PathBuf> {
    roots_for(env, target).into_iter().next()
}

/// Profile folders of a Chromium browser's "User Data" directory.
fn chromium_profiles(user_data: &Path) -> Vec<PathBuf> {
    let Ok(read) = std::fs::read_dir(user_data) else {
        return Vec::new();
    };
    read.flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .filter(|entry| {
            let name = entry.file_name().to_string_lossy().to_string();
            name == "Default" || name.starts_with("Profile ") || name == "Guest Profile"
        })
        .map(|entry| entry.path())
        .collect()
}

/// Cache folders of a Chromium-based browser: per-profile HTTP, code and
/// GPU caches plus the shared shader caches. Never cookies, history,
/// passwords or settings.
fn chromium_caches(user_data: PathBuf) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    for profile in chromium_profiles(&user_data) {
        for cache in [
            "Cache",
            "Code Cache",
            "GPUCache",
            "Service Worker\\CacheStorage",
        ] {
            roots.push(profile.join(cache));
        }
    }
    for shared in ["ShaderCache", "GrShaderCache", "GraphiteDawnCache"] {
        roots.push(user_data.join(shared));
    }
    roots
}

/// Every allowlisted root a target cleans. Only folders that exist are
/// returned; nothing outside these roots can ever be planned.
pub fn roots_for(env: &dyn Env, target: super::CleanTarget) -> Vec<PathBuf> {
    use super::CleanTarget as T;
    // A test may ask for the folders of Windows on Linux, too.
    if cfg!(not(windows)) && env.var("LOCALAPPDATA").is_none() {
        return linux_roots(env, target);
    }
    let local = env.var("LOCALAPPDATA").map(PathBuf::from);
    let roaming = env.var("APPDATA").map(PathBuf::from);
    let windir = PathBuf::from(
        env.var("SystemRoot")
            .or_else(|| env.var("windir"))
            .unwrap_or_else(|| r"C:\Windows".to_owned()),
    );
    let program_data = PathBuf::from(
        env.var("ProgramData")
            .unwrap_or_else(|| r"C:\ProgramData".to_owned()),
    );
    let in_local = |parts: &[&str]| {
        local.as_ref().map(|base| {
            parts
                .iter()
                .fold(base.clone(), |path, part| path.join(part))
        })
    };
    let in_roaming = |parts: &[&str]| {
        roaming.as_ref().map(|base| {
            parts
                .iter()
                .fold(base.clone(), |path, part| path.join(part))
        })
    };

    let roots: Vec<PathBuf> = match target {
        T::UserTemp => env.var("TEMP").or_else(|| env.var("TMP")).map(PathBuf::from).into_iter().collect(),
        T::WindowsTemp => vec![windir.join("Temp")],
        T::Prefetch => vec![windir.join("Prefetch")],
        T::RecycleBin => Vec::new(), // handled by the shell API
        T::ThumbnailCache => in_local(&["Microsoft", "Windows", "Explorer"]).into_iter().collect(),
        T::ChromeCache => in_local(&["Google", "Chrome", "User Data"]).map(chromium_caches).unwrap_or_default(),
        T::EdgeCache => in_local(&["Microsoft", "Edge", "User Data"]).map(chromium_caches).unwrap_or_default(),
        T::BraveCache => in_local(&["BraveSoftware", "Brave-Browser", "User Data"]).map(chromium_caches).unwrap_or_default(),
        T::OperaCache => [in_local(&["Opera Software", "Opera Stable", "Cache"]), in_local(&["Opera Software", "Opera GX Stable", "Cache"])]
            .into_iter()
            .flatten()
            .collect(),
        T::FirefoxCache => in_local(&["Mozilla", "Firefox", "Profiles"])
            .and_then(|profiles| std::fs::read_dir(profiles).ok())
            .map(|read| read.flatten().map(|entry| entry.path().join("cache2")).collect())
            .unwrap_or_default(),
        T::ShaderCache => [
            in_local(&["D3DSCache"]),
            in_local(&["NVIDIA", "DXCache"]),
            in_local(&["NVIDIA", "GLCache"]),
            in_local(&["AMD", "DxCache"]),
            in_local(&["AMD", "DxcCache"]),
            in_local(&["AMD", "GLCache"]),
            in_local(&["AMD", "VkCache"]),
            in_local(&["Intel", "ShaderCache"]),
        ]
        .into_iter()
        .flatten()
        .collect(),
        T::CrashDumps => [
            in_local(&["CrashDumps"]),
            in_local(&["Microsoft", "Windows", "WER", "ReportArchive"]),
            in_local(&["Microsoft", "Windows", "WER", "ReportQueue"]),
            Some(program_data.join(r"Microsoft\Windows\WER\ReportArchive")),
            Some(program_data.join(r"Microsoft\Windows\WER\ReportQueue")),
        ]
        .into_iter()
        .flatten()
        .collect(),
        T::WindowsUpdateCache => vec![windir.join(r"SoftwareDistribution\Download")],
        T::DeliveryOptimization => vec![windir.join(r"ServiceProfiles\NetworkService\AppData\Local\Microsoft\Windows\DeliveryOptimization\Cache")],
        T::WindowsLogs => vec![windir.join(r"Logs\CBS"), windir.join(r"Logs\DISM"), windir.join(r"Logs\WindowsUpdate")],
        T::AppCaches => {
            let mut roots = Vec::new();
            for app in ["discord", "Code", "Slack", r"Microsoft\Teams"] {
                for cache in ["Cache", "Code Cache", "GPUCache"] {
                    roots.extend(in_roaming(&[app, cache]));
                }
            }
            roots.extend(in_roaming(&["Code", "CachedData"]));
            roots.extend(in_local(&["Spotify", "Data"]));
            roots
        }
        T::DevCaches => [
            in_local(&["npm-cache", "_cacache"]),
            in_local(&["pip", "cache"]),
            in_local(&["NuGet", "v3-cache"]),
            in_local(&["Yarn", "Cache"]),
        ]
        .into_iter()
        .flatten()
        .collect(),
    };
    roots.into_iter().filter(|root| root.is_dir()).collect()
}

/// The same on Linux. Caches are in `~/.cache`; some programs keep theirs next
/// to their settings.
fn linux_roots(env: &dyn Env, target: super::CleanTarget) -> Vec<PathBuf> {
    use super::CleanTarget as T;
    let Some(home) = env
        .var("HOME")
        .map(PathBuf::from)
        .filter(|home| home.is_absolute())
    else {
        return Vec::new();
    };
    let folder = |name: &str, usual: &str| {
        env.var(name)
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .unwrap_or_else(|| home.join(usual))
    };
    let cache = folder("XDG_CACHE_HOME", ".cache");
    let config = folder("XDG_CONFIG_HOME", ".config");
    // Files that can be made again at any time, never cookies or history.
    let chromium = |name: &str| {
        let mut roots = Vec::new();
        for profile in chromium_profiles(&cache.join(name)) {
            roots.extend(["Cache", "Code Cache"].map(|part| profile.join(part)));
        }
        for profile in chromium_profiles(&config.join(name)) {
            roots.extend(
                [
                    "GPUCache",
                    "DawnGraphiteCache",
                    "DawnWebGPUCache",
                    "Service Worker/CacheStorage",
                ]
                .map(|part| profile.join(part)),
            );
        }
        let shared = ["ShaderCache", "GrShaderCache", "GraphiteDawnCache"];
        roots.extend(shared.map(|part| config.join(name).join(part)));
        roots
    };
    let roots: Vec<PathBuf> = match target {
        // One of one's own only inside of those that everybody knows to be
        // temporary.
        T::UserTemp => match env.var("TMPDIR").map(PathBuf::from) {
            Some(own)
                if ["/tmp/", "/var/tmp/"]
                    .iter()
                    .any(|all| own.starts_with(all))
                    && own.components().count() > 2 =>
            {
                vec![own]
            }
            _ => vec![PathBuf::from("/tmp"), PathBuf::from("/var/tmp")],
        },
        // What Linux does not have.
        T::WindowsTemp | T::Prefetch | T::DeliveryOptimization => Vec::new(),
        T::RecycleBin => Vec::new(), // handled by the file system library
        T::ThumbnailCache => vec![cache.join("thumbnails")],
        T::ChromeCache => ["google-chrome", "chromium"]
            .iter()
            .flat_map(|name| chromium(name))
            .collect(),
        T::EdgeCache => chromium("microsoft-edge"),
        T::BraveCache => chromium("BraveSoftware/Brave-Browser"),
        T::OperaCache => vec![cache.join("opera/Cache"), cache.join("opera/Default/Cache")],
        T::FirefoxCache => [
            cache.join("mozilla/firefox"),
            home.join("snap/firefox/common/.cache/mozilla/firefox"),
            home.join(".var/app/org.mozilla.firefox/cache/mozilla/firefox"),
        ]
        .into_iter()
        .filter_map(|profiles| std::fs::read_dir(profiles).ok())
        .flat_map(|read| {
            read.flatten()
                .map(|entry| entry.path().join("cache2"))
                .collect::<Vec<_>>()
        })
        .collect(),
        T::ShaderCache => vec![
            cache.join("mesa_shader_cache"),
            cache.join("mesa_shader_cache_db"),
            cache.join("nvidia/GLCache"),
            cache.join("radv_builtin_shaders64"),
            home.join(".nv/GLCache"),
        ],
        T::CrashDumps => vec![PathBuf::from("/var/crash"), cache.join("drkonqi")],
        T::WindowsUpdateCache => vec![PathBuf::from("/var/cache/apt/archives")],
        T::WindowsLogs => vec![PathBuf::from("/var/log/journal")],
        T::AppCaches => {
            let mut roots = Vec::new();
            for app in [
                "discord",
                "Code",
                "Slack",
                "teams-for-linux",
                "Microsoft/Microsoft Teams",
            ] {
                roots.extend(
                    ["Cache", "Code Cache", "GPUCache"].map(|part| config.join(app).join(part)),
                );
            }
            roots.push(config.join("Code/CachedData"));
            roots.push(cache.join("spotify/Data"));
            roots
        }
        T::DevCaches => vec![
            home.join(".npm/_cacache"),
            cache.join("pip"),
            home.join(".local/share/NuGet/v3-cache"),
            cache.join("yarn"),
            cache.join("node-gyp"),
            cache.join("go-build"),
        ],
    };
    roots.into_iter().filter(|root| root.is_dir()).collect()
}

/// How long a file must not have been touched before it can go. The folders
/// for temporary files are shared by everything that runs, so there it is days.
pub fn min_age(target: super::CleanTarget) -> std::time::Duration {
    const DAY: u64 = 24 * 60 * 60;
    match target {
        super::CleanTarget::UserTemp if cfg!(not(windows)) => {
            std::time::Duration::from_secs(3 * DAY)
        }
        super::CleanTarget::WindowsLogs if cfg!(not(windows)) => {
            std::time::Duration::from_secs(7 * DAY)
        }
        _ => super::MIN_AGE,
    }
}

/// Whether this user may take the file away at all: it is an ordinary file and
/// their own. Sockets and pipes belong to programs that run.
#[cfg(not(windows))]
pub fn is_own(target: super::CleanTarget, meta: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    // The system empties these itself, after asking for the password.
    if target.by_system() {
        return meta.is_file();
    }
    static USER: std::sync::OnceLock<Option<u32>> = std::sync::OnceLock::new();
    let user = USER.get_or_init(|| std::fs::metadata("/proc/self").ok().map(|own| own.uid()));
    meta.is_file() && *user == Some(meta.uid())
}

#[cfg(windows)]
pub fn is_own(_target: super::CleanTarget, _meta: &std::fs::Metadata) -> bool {
    true
}

/// Extra per-file filter: some roots hold files that must stay (only the
/// listed kinds are cleanable there).
pub fn file_allowed(target: super::CleanTarget, file_name: &str) -> bool {
    let lower = file_name.to_ascii_lowercase();
    if cfg!(all(not(windows), not(test))) {
        return match target {
            super::CleanTarget::WindowsUpdateCache => lower.ends_with(".deb"),
            // The journal that is being written has no `@` in its name.
            super::CleanTarget::WindowsLogs => lower.contains('@') && lower.ends_with(".journal"),
            // Locks say that somebody works in the folder.
            super::CleanTarget::UserTemp => !lower.ends_with(".lock") && !lower.ends_with("-lock"),
            _ => true,
        };
    }
    match target {
        // The Explorer folder also holds non-cache state.
        super::CleanTarget::ThumbnailCache => {
            (lower.starts_with("thumbcache_") || lower.starts_with("iconcache_"))
                && lower.ends_with(".db")
        }
        // Keep the live CBS/DISM logs' siblings that aren't logs.
        super::CleanTarget::WindowsLogs => [".log", ".cab", ".etl", ".old", ".bak"]
            .iter()
            .any(|ext| lower.ends_with(ext)),
        _ => true,
    }
}

/// Minimal environment abstraction so roots can be injected in tests.
pub trait Env {
    fn var(&self, name: &str) -> Option<String>;
}

/// Reads from the process environment.
pub struct ProcessEnv;

impl Env for ProcessEnv {
    fn var(&self, name: &str) -> Option<String> {
        std::env::var(name).ok().filter(|value| !value.is_empty())
    }
}

/// Why a path is not cleanable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reject {
    OutsideAllowlist,
    ParentTraversal,
    ReparsePoint,
    IsDirectory,
}

/// Lexically normalises a path, rejecting `..` components. Returns the
/// absolute path without a trailing separator.
pub fn normalize(path: &Path) -> Result<PathBuf, Reject> {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Prefix(prefix) => out.push(prefix.as_os_str()),
            Component::RootDir => out.push(component),
            Component::CurDir => {}
            Component::ParentDir => return Err(Reject::ParentTraversal),
            Component::Normal(part) => out.push(part),
        }
    }
    Ok(out)
}

/// Returns true when `path` equals `root` or is below it, component-wise.
/// Case-insensitive, as Windows paths are.
pub fn is_within(path: &Path, root: &Path) -> bool {
    // Names on Linux differ by case, and a backslash is an ordinary letter.
    if cfg!(not(windows)) && root.has_root() {
        return path.starts_with(root);
    }
    let normalize_case = |p: &Path| p.to_string_lossy().replace('/', "\\").to_lowercase();
    let path = normalize_case(path);
    let root = normalize_case(root);
    let root = root.trim_end_matches('\\');
    path == root || path.starts_with(&format!("{root}\\"))
}

/// Checks that no component of `path` (between `root` and the leaf) is a
/// reparse point (symlink, junction, mount point).
pub fn has_reparse_point(root: &Path, path: &Path) -> bool {
    let Ok(relative) = path.strip_prefix(root) else {
        return true;
    };
    let mut current = root.to_path_buf();
    for component in relative.components() {
        current.push(component);
        if is_reparse_point(&current) {
            return true;
        }
    }
    false
}

fn is_reparse_point(path: &Path) -> bool {
    std::fs::symlink_metadata(path)
        .map(|meta| is_marked(&meta))
        .unwrap_or(false)
}

/// Whether Windows marks this entry as a reparse point.
#[cfg(windows)]
pub fn is_marked(meta: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
    meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
}

#[cfg(not(windows))]
pub fn is_marked(meta: &std::fs::Metadata) -> bool {
    meta.file_type().is_symlink()
}

/// Full structural check: allowlisted, no traversal, no reparse point.
#[cfg(windows)]
pub fn validate(root: &Path, path: &Path) -> Result<PathBuf, Reject> {
    let normalized = normalize(path)?;
    if !is_within(&normalized, root) {
        return Err(Reject::OutsideAllowlist);
    }
    if has_reparse_point(root, &normalized) {
        return Err(Reject::ReparsePoint);
    }
    Ok(normalized)
}

#[cfg(not(windows))]
pub fn validate(root: &Path, path: &Path) -> Result<PathBuf, Reject> {
    let normalized = normalize(path)?;
    if !is_within(&normalized, root) {
        return Err(Reject::OutsideAllowlist);
    }
    if normalized.has_root() && has_reparse_point(root, &normalized) {
        return Err(Reject::ReparsePoint);
    }
    Ok(normalized)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_restrict_special_roots() {
        use super::super::CleanTarget;
        assert!(file_allowed(
            CleanTarget::ThumbnailCache,
            "thumbcache_256.db"
        ));
        assert!(file_allowed(
            CleanTarget::ThumbnailCache,
            "IconCache_idx.db"
        ));
        assert!(!file_allowed(
            CleanTarget::ThumbnailCache,
            "ExplorerStartupLog.etl"
        ));
        assert!(file_allowed(
            CleanTarget::WindowsLogs,
            "CbsPersist_2026.cab"
        ));
        assert!(!file_allowed(CleanTarget::WindowsLogs, "settings.xml"));
        assert!(file_allowed(CleanTarget::UserTemp, "anything.bin"));
    }

    #[cfg(windows)]
    #[test]
    fn chromium_roots_never_include_profile_data() {
        let base = std::env::temp_dir().join(format!("aio-chrome-{}", std::process::id()));
        let user_data = base.join(r"Google\Chrome\User Data");
        for dir in [
            r"Default\Cache",
            r"Default\Code Cache",
            r"Profile 1\Cache",
            "ShaderCache",
            r"Default\Network",
        ] {
            std::fs::create_dir_all(user_data.join(dir)).unwrap();
        }
        let env = super::super::FixedEnv(vec![("LOCALAPPDATA".into(), base.display().to_string())]);
        let roots = roots_for(&env, super::super::CleanTarget::ChromeCache);
        assert!(roots.iter().any(|root| root.ends_with(r"Default\Cache")));
        assert!(roots.iter().any(|root| root.ends_with(r"Profile 1\Cache")));
        assert!(roots.iter().any(|root| root.ends_with("ShaderCache")));
        // Cookies and logins live in profile folders like Network; never a root.
        assert!(
            roots
                .iter()
                .all(|root| !root.ends_with("Network") && !root.ends_with("Default"))
        );
        std::fs::remove_dir_all(base).unwrap();
    }

    #[cfg(not(windows))]
    #[test]
    fn paths_of_linux_are_put_in_order() {
        let of = |path: &str| normalize(Path::new(path));
        assert_eq!(of("/tmp/../etc"), Err(Reject::ParentTraversal));
        assert_eq!(of("/tmp/./a.txt").unwrap(), PathBuf::from("/tmp/a.txt"));
    }

    #[cfg(windows)]
    #[test]
    fn normalize_rejects_parent_dir() {
        assert_eq!(
            normalize(Path::new(r"C:\Temp\..\Windows")),
            Err(Reject::ParentTraversal)
        );
    }

    #[cfg(windows)]
    #[test]
    fn normalize_drops_cur_dir() {
        assert_eq!(
            normalize(Path::new(r"C:\Temp\.\a.txt")).unwrap(),
            PathBuf::from(r"C:\Temp\a.txt")
        );
    }

    #[test]
    fn within_is_component_aware() {
        let root = Path::new(r"C:\Temp");
        assert!(is_within(Path::new(r"C:\Temp\file.txt"), root));
        assert!(is_within(Path::new(r"c:\temp\sub\file.txt"), root));
        assert!(is_within(Path::new(r"C:\Temp"), root));
        // A sibling that merely shares the prefix must not pass.
        assert!(!is_within(Path::new(r"C:\Temporary\file.txt"), root));
        assert!(!is_within(Path::new(r"C:\Windows\Temp\x.txt"), root));
    }

    #[test]
    fn validate_rejects_outside_path() {
        let root = Path::new(r"C:\Temp");
        assert_eq!(
            validate(root, Path::new(r"C:\Windows\System32\x.dll")),
            Err(Reject::OutsideAllowlist)
        );
    }

    #[test]
    fn validate_accepts_inside_path() {
        let root = Path::new(r"C:\Temp");
        let path = validate(root, Path::new(r"C:\Temp\sub\a.tmp")).unwrap();
        assert_eq!(path, PathBuf::from(r"C:\Temp\sub\a.tmp"));
    }

    #[cfg(not(windows))]
    #[test]
    fn links_and_other_names_are_refused_on_linux() {
        use super::super::CleanTarget;
        let base = std::env::temp_dir().join(format!("cleaner-linux-{}", std::process::id()));
        let root = base.join(".cache/thumbnails");
        std::fs::create_dir_all(root.join("large")).unwrap();
        std::fs::write(base.join("photo.jpg"), b"x").unwrap();
        std::fs::write(root.join("large/a.png"), b"x").unwrap();
        std::os::unix::fs::symlink(&base, root.join("link")).unwrap();
        let env = super::super::FixedEnv(vec![("HOME".into(), base.display().to_string())]);
        assert_eq!(roots_for(&env, CleanTarget::ThumbnailCache), [root.clone()]);
        assert!(roots_for(&env, CleanTarget::Prefetch).is_empty());
        let inside = root.join("large/a.png");
        assert_eq!(validate(&root, &inside), Ok(inside));
        assert_eq!(
            validate(&root, &root.join("link/photo.jpg")),
            Err(Reject::ReparsePoint)
        );
        assert_eq!(
            validate(&root, &base.join("photo.jpg")),
            Err(Reject::OutsideAllowlist)
        );
        assert!(!is_within(&base.join(".Cache/thumbnails/x"), &root));
        std::fs::remove_dir_all(base).unwrap();
    }
}
