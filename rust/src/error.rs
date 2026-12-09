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
    /// The folder or the role doesn't accept this entry (the wrong kind, the wrong source, or too
    /// large), or a hook or a validator refused it.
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
    /// A user folder with this path exists already, a folder would move into itself, or a model
    /// uses the entry in a role that restricts deletion.
    #[error("{0}")]
    #[status(409)]
    Conflict(String),
    /// No connection with this ID.
    #[error("no connection `{0}`")]
    #[status(404)]
    ConnectionNotFound(String),
    /// No variant with this name: it isn't in the registered `Variants` enum.
    #[error("no variant `{0}`")]
    #[status(404)]
    UnknownVariant(String),
    /// No source with this name is registered.
    #[error("no source `{0}`")]
    #[status(422)]
    UnknownSource(String),
    /// No connector with this name is registered.
    #[error("no connector `{0}`")]
    #[status(422)]
    UnknownConnector(String),
    /// No registered source recognizes this URL.
    #[error("no source recognizes `{0}`")]
    #[status(422)]
    UnknownUrl(String),
    /// The authorizer refused.
    #[error("this action is not allowed")]
    #[status(403)]
    Forbidden,
    /// An external system refused the request or didn't answer as expected.
    #[error("{0}")]
    #[status(502)]
    Connector(String),
    /// The account of a connection is no longer authorized: the connector answered 401, or its
    /// token couldn't be refreshed. The sync marks the connection `failed`.
    #[error("{0}")]
    #[status(401)]
    Unauthorized(String),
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

/// Refuses an action with `message`, from a hook, a validator, or code of your own. The HTTP API
/// answers with a 422 and the message.
pub fn reject(message: impl Into<String>) -> Error {
    Error::Rejected(message.into())
}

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

from_laravel!(
    laravel::db::sqlx::Error,
    laravel::http::client::Error,
    serde_json::Error,
    std::io::Error,
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wrapped_laravel_error_keeps_its_status() {
        let error = Error::from(laravel::Error::msg("id is required"));
        assert!(matches!(&error, Error::Laravel(_)));
        let error: laravel::Error = error.into_laravel();
        assert!(error.to_string().contains("id is required"));
        let error = Error::Rejected("no".to_owned());
        assert_eq!(
            error.into_laravel().status(),
            laravel::http::StatusCode::UNPROCESSABLE_ENTITY
        );
        assert_eq!(reject("no").to_string(), "no");
        assert!(
            Error::invalid_path("a//b", "empty segment")
                .to_string()
                .contains("a//b")
        );
    }

    #[test]
    fn common_errors_become_cabinet_errors() {
        let error = Error::from(serde_json::Error::io(std::io::Error::other("boom")));
        assert!(matches!(error, Error::Laravel(_)));
        let error = Error::from(std::io::Error::other("boom"));
        assert!(matches!(error, Error::Laravel(_)));
    }
}
