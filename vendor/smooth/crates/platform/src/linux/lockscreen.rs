/// Who chooses the picture.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Source {
    /// The user has chosen one, and it can be exchanged.
    #[default]
    Picture,
    Spotlight,
    Slideshow,
    /// The administrator of this computer.
    Managed,
}
