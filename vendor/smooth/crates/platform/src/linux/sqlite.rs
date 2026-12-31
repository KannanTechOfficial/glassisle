//! Reading the databases of other programs, with the library that is on every desktop. Without it there is nothing to tell.
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::sync::OnceLock;

extern "C" {
    fn dlopen(name: *const c_char, how: c_int) -> *mut c_void;
    fn dlsym(from: *mut c_void, name: *const c_char) -> *mut c_void;
}
type Raw = *mut c_void;
struct Lib {
    open: unsafe extern "C" fn(*const c_char, *mut Raw, c_int, *const c_char) -> c_int,
    wait: unsafe extern "C" fn(Raw, c_int) -> c_int,
    prepare: unsafe extern "C" fn(Raw, *const c_char, c_int, *mut Raw, *mut *const c_char) -> c_int,
    bind: unsafe extern "C" fn(Raw, c_int, i64) -> c_int,
    step: unsafe extern "C" fn(Raw) -> c_int,
    count: unsafe extern "C" fn(Raw) -> c_int,
    text: unsafe extern "C" fn(Raw, c_int) -> *const c_char,
    done: unsafe extern "C" fn(Raw) -> c_int,
    close: unsafe extern "C" fn(Raw) -> c_int,
}
fn lib() -> Option<&'static Lib> {
    static LIB: OnceLock<Option<Lib>> = OnceLock::new();
    LIB.get_or_init(|| unsafe {
        let l = dlopen(c"libsqlite3.so.0".as_ptr(), 2);
        if l.is_null() {
            return None;
        }
        // The types are those of the header of SQLite, which has not changed them since version 3.
        macro_rules! get {
            ($n:literal) => {{
                let f = dlsym(l, $n.as_ptr());
                if f.is_null() {
                    return None;
                }
                std::mem::transmute(f)
            }};
        }
        Some(Lib {
            open: get!(c"sqlite3_open_v2"),
            wait: get!(c"sqlite3_busy_timeout"),
            prepare: get!(c"sqlite3_prepare_v2"),
            bind: get!(c"sqlite3_bind_int64"),
            step: get!(c"sqlite3_step"),
            count: get!(c"sqlite3_column_count"),
            text: get!(c"sqlite3_column_text"),
            done: get!(c"sqlite3_finalize"),
            close: get!(c"sqlite3_close_v2"),
        })
    })
    .as_ref()
}

pub struct Db(PathBuf);
impl Db {
    pub fn open(path: &Path) -> Option<Db> {
        path.is_file().then(|| Db(path.into()))
    }
    /// Every value as text, nothing as an empty one. `arg` stands for `?1`.
    pub fn rows(&self, sql: &CStr, arg: i64) -> Option<Vec<Vec<String>>> {
        // A browser keeps its own to itself while it runs. Then it is read as it lies on the disk.
        self.read(sql, arg, false).or_else(|| self.read(sql, arg, true))
    }
    fn read(&self, sql: &CStr, arg: i64, as_it_is: bool) -> Option<Vec<Vec<String>>> {
        const ONLY_READ: c_int = 1;
        const ADDRESS: c_int = 0x40;
        const ROW: c_int = 100;
        const DONE: c_int = 101;
        let l = lib()?;
        let name = format!("file:{}?mode=ro{}", crate::files::encoded(&self.0.to_string_lossy()), if as_it_is { "&immutable=1" } else { "" });
        let name = CString::new(name).ok()?;
        unsafe {
            let (mut db, mut q) = (null_mut(), null_mut());
            let mut out = None;
            if (l.open)(name.as_ptr(), &mut db, ONLY_READ | ADDRESS, null()) == 0 {
                (l.wait)(db, 100);
                if (l.prepare)(db, sql.as_ptr(), -1, &mut q, null_mut()) == 0 {
                    // One without a place for it does not mind.
                    (l.bind)(q, 1, arg);
                    let (n, mut rows) = ((l.count)(q), vec![]);
                    let end = loop {
                        let s = (l.step)(q);
                        if s != ROW {
                            break s;
                        }
                        let one = |i| {
                            let t = (l.text)(q, i);
                            if t.is_null() {
                                String::new()
                            } else {
                                CStr::from_ptr(t).to_string_lossy().into_owned()
                            }
                        };
                        rows.push((0..n).map(one).collect());
                    };
                    out = (end == DONE).then_some(rows);
                    (l.done)(q);
                }
            }
            (l.close)(db);
            out
        }
    }
}
#[cfg(test)]
#[test]
fn a_database_is_read() {
    // An empty file is one without anything in it.
    let f = std::env::temp_dir().join(format!("glassisle test {}.db", std::process::id()));
    std::fs::write(&f, "").unwrap();
    let db = Db::open(&f).unwrap();
    assert_eq!(db.rows(c"SELECT ?1 + 1, NULL, 'a b' UNION ALL SELECT 2, 'x', ''", 41), Some(vec![vec!["42".into(), String::new(), "a b".into()], vec!["2".into(), "x".into(), String::new()]]));
    assert_eq!(db.rows(c"SELECT x FROM nowhere", 0), None);
    std::fs::remove_file(f).unwrap();
}
