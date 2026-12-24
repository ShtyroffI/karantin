use std::fmt;

/// Why Metal could not be set up.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RenderError {
    NoVideoChip,
    EmptyPicture,
    OutOfVideoMemory(&'static str),
    MissingShader(&'static str),
    Metal(String),
    WrongGroundMarks,
}

impl fmt::Display for RenderError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoVideoChip => write!(formatter, "Metal is not available on this computer"),
            Self::EmptyPicture => write!(formatter, "a picture needs a width and a height"),
            Self::OutOfVideoMemory(what) => write!(formatter, "no video memory for {what}"),
            Self::MissingShader(name) => write!(formatter, "shader {name} is missing"),
            Self::Metal(message) => write!(formatter, "Metal error: {message}"),
            Self::WrongGroundMarks => write!(formatter, "ground marks do not fill their grid"),
        }
    }
}

impl std::error::Error for RenderError {}
