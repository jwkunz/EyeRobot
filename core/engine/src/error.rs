use std::fmt;

#[derive(Debug)]
pub enum Error {
    /// The model failed to load or run.
    Model(eyerobot_ncnn::Error),
    /// The input could not be read as a picture.
    Read(String),
    /// The result could not be written.
    Write(String),
    /// The input or the result is bigger than something can handle.
    TooLarge(String),
    /// Settings that cannot be honoured.
    Invalid(String),
    Cancelled,
}

pub type Result<T> = std::result::Result<T, Error>;

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Model(error) => write!(f, "{error}"),
            Error::Read(why) => write!(f, "could not read the picture: {why}"),
            Error::Write(why) => write!(f, "could not save the result: {why}"),
            Error::TooLarge(why) | Error::Invalid(why) => write!(f, "{why}"),
            Error::Cancelled => write!(f, "cancelled"),
        }
    }
}

impl std::error::Error for Error {}

impl From<eyerobot_ncnn::Error> for Error {
    fn from(error: eyerobot_ncnn::Error) -> Self {
        Error::Model(error)
    }
}
