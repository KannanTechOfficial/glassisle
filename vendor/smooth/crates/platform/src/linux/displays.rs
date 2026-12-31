#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Show {
    /// Only that of the computer.
    First,
    /// The same on all.
    Same,
    Extend,
    /// Only the other one.
    Second,
}

impl Show {
    pub const ALL: [Show; 4] = [Show::First, Show::Same, Show::Extend, Show::Second];
}
