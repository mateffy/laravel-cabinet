use laravel::errors::Status;

/// What can go wrong in cabinet. Each error has the HTTP status the API answers with.
#[derive(Debug, thiserror::Error, Status)]
pub enum Error {
    /// A folder path or a name that isn't allowed, such as one with `..` or a control character.
    #[error("the path `{path}` is not valid: {reason}")]
    #[status(422)]
    InvalidPath {
        /// The path as given.
        path: String,
        /// Why it isn't valid.
        reason: &'static str,
    },
    /// The folder doesn't accept this entry: the wrong kind, the wrong source, or too large.
    #[error("{0}")]
    #[status(422)]
    Rejected(String),
    /// No entry with this ID.
    #[error("no entry `{0}`")]
    #[status(404)]
    EntryNotFound(String),
    /// No folder at this path.
    #[error("no folder `{0}`")]
    #[status(404)]
    FolderNotFound(String),
    /// Fixed folders and model folders come from code; users can't rename, move, or delete them.
    #[error("the folder `{0}` is fixed in code")]
    #[status(403)]
    FixedFolder(String),
    /// A dynamic folder with this path already exists, or a folder would move into itself.
    #[error("{0}")]
    #[status(409)]
    Conflict(String),
    /// No variant with this name: it isn't in the registered `Variants` enum.
    #[error("no variant `{0}`")]
    #[status(404)]
    UnknownVariant(String),
    /// No source with this name is registered.
    #[error("no source `{0}`")]
    #[status(422)]
    UnknownSource(String),
    /// No registered source recognizes this URL.
    #[error("no source recognizes `{0}`")]
    #[status(422)]
    UnknownUrl(String),
    /// The authorizer refused.
    #[error("this action is not allowed")]
    #[status(403)]
    Forbidden,
    /// An error from Laravel, such as a database or a disk error.
    #[error("{0}")]
    Laravel(laravel::Error),
}

impl From<laravel::Error> for Error {
    fn from(error: laravel::Error) -> Self {
        Self::Laravel(error)
    }
}

impl Error {
    /// The error as a Laravel error, keeping the status of a wrapped Laravel error such as a `404`.
    pub fn into_laravel(self) -> laravel::Error {
        match self {
            Self::Laravel(error) => error,
            other => laravel::Error::from(other),
        }
    }
}

/// A result with a cabinet [`Error`].
pub type Result<T, E = Error> = std::result::Result<T, E>;

impl Error {
    pub(crate) fn invalid_path(path: impl Into<String>, reason: &'static str) -> Self {
        Self::InvalidPath {
            path: path.into(),
            reason,
        }
    }
}

macro_rules! from_laravel {
    ($($type:ty),* $(,)?) => {$(
        impl From<$type> for Error {
            fn from(error: $type) -> Self {
                Self::Laravel(laravel::Error::from(error))
            }
        }
    )*};
}

from_laravel!(laravel::db::sqlx::Error, serde_json::Error, std::io::Error);
