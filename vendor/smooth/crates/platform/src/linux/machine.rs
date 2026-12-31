#[derive(Clone, Debug, PartialEq, Default)]
pub struct Machine {
    pub processor: Processor,
    pub memory: Memory,
    pub drives: Vec<Drive>,
    pub graphics: Vec<Graphics>,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Processor {
    pub name: String,
    /// In MHz.
    pub base: u32,
    pub now: u32,
    pub cores: u32,
    pub logical: u32,
    /// Level 1 to 3, in bytes.
    pub cache: [u64; 3],
    pub processes: u32,
    pub threads: u32,
    pub handles: u32,
    /// Seconds since it was switched on.
    pub up: u64,
}

/// In bytes.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Memory {
    pub available: u64,
    pub cached: u64,
    pub committed: u64,
    pub limit: u64,
    pub paged: u64,
    pub fixed: u64,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Drive {
    pub number: u32,
    /// `C: E:`
    pub letters: String,
    pub model: String,
    /// `None` when the drive does not say.
    pub solid: Option<bool>,
    pub size: u64,
    /// 0–1.
    pub busy: f32,
    /// Bytes per second.
    pub read: f64,
    pub write: f64,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Graphics {
    pub name: String,
    /// The busiest of its parts, as Task Manager counts, 0–1.
    pub busy: f32,
    pub used: u64,
    pub total: u64,
    /// In degrees Celsius.
    pub heat: Option<f32>,
}
