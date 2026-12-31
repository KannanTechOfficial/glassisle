#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Mouse,
    Keyboard,
    Headset,
    Controller,
    Other,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Device {
    /// The same for a mouse and its cable.
    pub key: String,
    pub name: String,
    pub kind: Kind,
    /// `None`: it has not said yet.
    pub percent: Option<u8>,
    pub charging: bool,
    /// Asleep, switched off or out of reach: the number is the last one it gave.
    pub away: bool,
    /// It only knows a few steps, such as "low".
    pub rough: bool,
}

pub enum Cmd {
    /// Whether anybody wants to know.
    On(bool),
    Look,
}
