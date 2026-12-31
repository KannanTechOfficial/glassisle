#[derive(Clone, Debug, PartialEq, Default)]
pub struct Gpu {
    /// What Windows calls it until it starts again.
    pub id: u64,
    pub name: String,
    /// 0–1.
    pub load: f32,
    pub used: u64,
    pub total: u64,
    /// Not every one tells it.
    pub celsius: Option<f32>,
}
