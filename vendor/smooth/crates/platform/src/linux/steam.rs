use std::path::PathBuf;

/// Steam itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Steam {
    /// Its program.
    pub exe: String,
    /// It runs, and somebody is signed in.
    pub online: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Game {
    pub id: u32,
    /// Empty if Steam does not say it anywhere that can be read. The picture shows it then.
    pub name: String,
    /// Its files are here.
    pub installed: bool,
    /// Seconds since 1970; 0 for never.
    pub played: i64,
    /// The high picture of the library, and the wide one.
    pub tall: Option<PathBuf>,
    pub wide: Option<PathBuf>,
}

/// `None`: it is not installed.
pub fn now() -> Option<Steam> {
    None
}
pub fn games() -> Vec<Game> {
    vec![]
}
