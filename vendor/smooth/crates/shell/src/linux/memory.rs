//! Memory that is no longer needed goes back to the system.
#[cfg(target_env = "gnu")]
mod libc {
    use std::ffi::c_int;
    pub const TRIM: c_int = -1;
    pub const MMAP: c_int = -3;
    pub const ARENAS: c_int = -8;
    extern "C" {
        pub fn mallopt(what: c_int, to: c_int) -> c_int;
        pub fn malloc_trim(keep: usize) -> c_int;
    }
}

/// Before the first thread. Otherwise each of them, and there are dozens that mostly wait, keeps a store of its own of up to
/// many megabytes, and what was read once stays in there for good.
pub fn begin() {
    #[cfg(target_env = "gnu")]
    // SAFETY: numbers only, and nobody else is there yet.
    unsafe {
        libc::mallopt(libc::ARENAS, 2);
        // Pictures are maps of their own, which are gone when they are.
        libc::mallopt(libc::MMAP, 256 * 1024);
        libc::mallopt(libc::TRIM, 1024 * 1024);
    }
}
/// Something large is over, such as an open panel.
pub fn tidy() {
    #[cfg(target_env = "gnu")]
    // SAFETY: it locks what it looks at.
    unsafe {
        libc::malloc_trim(0);
    }
}
