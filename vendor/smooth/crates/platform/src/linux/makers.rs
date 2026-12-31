#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Maker {
    Nvidia,
    Amd,
}

impl Maker {
    pub fn name(self) -> &'static str {
        match self {
            Maker::Nvidia => "NVIDIA",
            Maker::Amd => "AMD Software",
        }
    }
    /// How the names of its programs begin, the most useful one first.
    fn programs(self) -> &'static [&'static str] {
        match self {
            Maker::Nvidia => &["NVIDIA App", "NVIDIA GeForce Experience", "GeForce Experience", "NVIDIA Control Panel"],
            Maker::Amd => &["AMD Software", "AMD Radeon Software", "AMD Radeon Settings"],
        }
    }
    /// The programs whose icon it is.
    fn owners(self) -> &'static [&'static str] {
        match self {
            Maker::Nvidia => &["nvdisplay.container.exe", "nvcontainer.exe"],
            Maker::Amd => &["radeonsoftware.exe"],
        }
    }
    /// Which of these programs (id and name) it can open, the most useful one first.
    pub fn opens<'a>(self, apps: impl Iterator<Item = (&'a str, &'a str)> + Clone) -> Vec<(&'a str, &'a str)> {
        self.programs().iter().flat_map(|p| apps.clone().filter(move |a| a.1.starts_with(p))).collect()
    }
}
