//! Connectors: code that lists and reads files in an external system, such as `SharePoint` or
//! an SFTP server. A connector with a name replaces the one that is registered under the same name,
//! as sources do.
//!
//! ```ignore
//! CabinetServiceProvider::new().connector(Graph::new())
//! ```
//!
//! The file-system connectors `sftp`, `ftp`, `webdav`, and `s3` are behind the `filesystem`
//! feature, which is off by default. They are the connectors of section 9.1 that use `OpenDAL`;
//! the cloud connectors `graph`, `google`, and `dropbox` are always there.
//!
//! A connector gets the connection's `config` and its decrypted `credentials`, and can store new
//! credentials, such as a refreshed OAuth token. Section 9.2 of the specification gives the
//! interface.

mod dropbox;
#[cfg(feature = "filesystem")]
mod fs;
mod google;
mod graph;
mod http;
pub(crate) mod oauth;

use std::fmt;
use std::sync::{Arc, Mutex, PoisonError};

use futures::future::BoxFuture;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::connection::Connection;
use crate::{Kind, Result};

pub use self::dropbox::Dropbox;
#[cfg(feature = "filesystem")]
pub use self::fs::{Ftp, S3, Sftp, Webdav};
pub use self::google::Google;
pub use self::graph::Graph;
pub use self::oauth::OAuth;

/// Which optional methods of a connector work. The JSON array names every capability that is on.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "the capabilities of the specification are five flags"
)]
pub struct Capabilities {
    /// `thumbnail` returns bytes.
    pub thumbnails: bool,
    /// `changes` returns what changed since a cursor.
    pub changes: bool,
    /// `feed` returns the items of a named feed.
    pub feeds: bool,
    /// `search` finds items by text.
    pub search: bool,
    /// The connector connects through OAuth.
    pub oauth: bool,
}

impl Capabilities {
    /// The capabilities that are on, in the order of the specification.
    pub fn names(self) -> Vec<&'static str> {
        let pairs = [
            (self.thumbnails, "thumbnails"),
            (self.changes, "changes"),
            (self.feeds, "feeds"),
            (self.search, "search"),
            (self.oauth, "oauth"),
        ];
        pairs.iter().filter(|(on, _)| *on).map(|(_, name)| *name).collect()
    }
}

/// How a mount names a folder: by an ID of the system, or by its path.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Identity {
    /// By an ID, such as a drive item ID. Cabinet keeps the folder IDs of each path in the cache.
    #[default]
    Id,
    /// By the path inside the connection's root, such as an SFTP path.
    Path,
}

/// One item of an external system: section 9.2.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(export))]
pub struct RemoteItem {
    /// Its ID in the system.
    pub id: String,
    /// The ID of the folder that holds it.
    pub parent: Option<String>,
    /// Its name.
    pub name: String,
    /// Whether it is a folder. Folders go into `Listing.folders`; files into `Listing.remote`.
    pub folder: bool,
    /// Its kind.
    pub kind: Kind,
    /// Its MIME type.
    pub mime: Option<String>,
    /// Its size in bytes.
    pub size: Option<u64>,
    /// Its version, such as an etag, a `cTag`, or a `rev`.
    pub version: Option<String>,
    /// When it changed, in ISO 8601, UTC.
    pub modified: Option<String>,
    /// Where to open it.
    pub web_url: Option<String>,
}

/// One page of items, and where the next page starts.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemotePage {
    /// The items of the page, folders and files.
    pub items: Vec<RemoteItem>,
    /// The cursor of the next page, or `None` for the last page.
    pub cursor: Option<String>,
}

/// What changed since a cursor: the changed items, the IDs of the removed items, and the cursor
/// to ask from next time.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Changes {
    /// The items that are new or changed. A changed item carries its new version.
    pub changed: Vec<RemoteItem>,
    /// The IDs of the items that are gone.
    pub deleted: Vec<String>,
    /// The position to ask from next time.
    pub cursor: Option<String>,
}

/// A connector's settings and the account's decrypted credentials, for one call.
#[derive(Clone)]
pub struct Connect {
    /// The connection's ID.
    pub connection_id: String,
    /// The connector settings, such as a site ID or a host.
    pub config: Map<String, Value>,
    credentials: Arc<Mutex<Map<String, Value>>>,
}

impl fmt::Debug for Connect {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Connect")
            .field("connection_id", &self.connection_id)
            .field("config", &self.config)
            .finish_non_exhaustive()
    }
}

impl Connect {
    /// The settings and credentials of `connection`.
    pub(crate) fn of(connection: &Connection) -> Self {
        Self {
            connection_id: connection.id.clone(),
            config: connection.config.clone(),
            credentials: Arc::new(Mutex::new(connection.credentials.clone().unwrap_or_default())),
        }
    }

    /// The settings and credentials of a test call, with a fixed connection ID.
    #[cfg(test)]
    pub(crate) fn for_test(credentials: &Value) -> Self {
        Self {
            connection_id: "test".to_owned(),
            config: Map::new(),
            credentials: Arc::new(Mutex::new(credentials.as_object().cloned().unwrap_or_default())),
        }
    }

    /// The account's credentials.
    pub fn credentials(&self) -> Map<String, Value> {
        self.credentials.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// The credential named `name`, when it is a non-empty string.
    pub fn credential(&self, name: &str) -> Option<String> {
        self.credentials()
            .get(name)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
    }

    /// The setting named `name`, when it is a non-empty string.
    pub fn setting(&self, name: &str) -> Option<String> {
        self.config
            .get(name)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
    }

    /// Stores new credentials, such as a token that the connector refreshed. Later calls of this
    /// connection read them.
    pub async fn store_credentials(&self, credentials: Map<String, Value>) -> Result<()> {
        crate::connection::store_credentials(&self.connection_id, credentials.clone()).await?;
        *self.credentials.lock().unwrap_or_else(PoisonError::into_inner) = credentials;
        Ok(())
    }
}

/// A field of the connect form, for `GET /connectors`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(export))]
pub struct ConnectorField {
    /// The key in `config` or `credentials`.
    pub name: String,
    /// The text next to the field.
    pub label: String,
    /// The field's type.
    #[serde(rename = "type")]
    pub kind: FieldType,
    /// Whether the field must have a value.
    pub required: bool,
}

/// The type of a [`ConnectorField`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(export, rename_all = "snake_case"))]
pub enum FieldType {
    /// One line of text.
    Text,
    /// A secret; the field hides what is typed.
    Password,
    /// A number.
    Number,
    /// A URL.
    Url,
    /// Several lines of text.
    Textarea,
}

impl ConnectorField {
    /// A field of the connect form, for a connector of your own.
    pub fn new(name: &str, label: &str, kind: FieldType, required: bool) -> Self {
        Self {
            name: name.to_owned(),
            label: label.to_owned(),
            kind,
            required,
        }
    }
}

/// A connector as `GET /connectors` returns it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(export))]
pub struct ConnectorInfo {
    /// The connector's name, such as `graph`.
    pub name: &'static str,
    /// The name the browser shows, such as `Microsoft 365`.
    pub label: &'static str,
    /// Whether the connector connects through OAuth.
    pub oauth: bool,
    /// Which optional methods work.
    pub capabilities: Vec<&'static str>,
    /// The settings that are stored as they are.
    pub config: Vec<ConnectorField>,
    /// The secrets. The server encrypts them and never sends them back.
    pub credentials: Vec<ConnectorField>,
}

/// Code that lists and reads files in an external system. Implement it for a system of your own,
/// and register it with [`CabinetServiceProvider::connector`](crate::CabinetServiceProvider::connector).
pub trait Connector: fmt::Debug + Send + Sync + 'static {
    /// The name in the database and in folder rules, such as `graph`. At most 32 characters.
    const NAME: &'static str;

    /// The name the browser shows in the connect form, such as `Microsoft 365`.
    const LABEL: &'static str;

    /// Which optional methods work. The required methods `list`, `stat`, and `read` always work.
    fn capabilities(&self) -> Capabilities {
        Capabilities::default()
    }

    /// How the connector names folders. The default is by ID.
    fn identity(&self) -> Identity {
        Identity::Id
    }

    /// The feeds of a mount, without the `@`, such as `recent` and `shared`.
    fn feeds(&self) -> &'static [&'static str] {
        &[]
    }

    /// The settings of the connect form.
    fn config_fields(&self) -> Vec<ConnectorField> {
        Vec::new()
    }

    /// The credential fields of the connect form.
    fn credential_fields(&self) -> Vec<ConnectorField> {
        Vec::new()
    }

    /// One page of the items in a remote folder, and the cursor of the next page. `folder` is the
    /// remote folder's ID, or its path inside the connection's root for an
    /// [`Identity::Path`] connector. `folder` is `None` for the root.
    fn list<'a>(
        &'a self,
        connect: &'a Connect,
        folder: Option<&'a str>,
        cursor: Option<&'a str>,
    ) -> BoxFuture<'a, Result<RemotePage>>;

    /// One item, or `None` when it doesn't exist.
    fn stat<'a>(&'a self, connect: &'a Connect, id: &'a str) -> BoxFuture<'a, Result<Option<RemoteItem>>>;

    /// The bytes of an item.
    fn read<'a>(&'a self, connect: &'a Connect, id: &'a str) -> BoxFuture<'a, Result<Vec<u8>>>;

    /// The bytes of a thumbnail of an item. `size` is the longest side in pixels.
    fn thumbnail<'a>(
        &'a self,
        connect: &'a Connect,
        id: &'a str,
        size: Option<u32>,
    ) -> BoxFuture<'a, Result<Option<Vec<u8>>>> {
        let (_, _, _) = (connect, id, size);
        Box::pin(async { Ok(None) })
    }

    /// What changed and what is gone since `cursor`, and the new cursor.
    fn changes<'a>(&'a self, connect: &'a Connect, cursor: Option<&'a str>) -> BoxFuture<'a, Result<Option<Changes>>> {
        let (_, _) = (connect, cursor);
        Box::pin(async { Ok(None) })
    }

    /// The items of the feed `name`, such as `recent`.
    fn feed<'a>(
        &'a self,
        connect: &'a Connect,
        name: &'a str,
        cursor: Option<&'a str>,
    ) -> BoxFuture<'a, Result<Option<RemotePage>>> {
        let (_, _, _) = (connect, name, cursor);
        Box::pin(async { Ok(None) })
    }

    /// The items that match `text`.
    fn search<'a>(
        &'a self,
        connect: &'a Connect,
        text: &'a str,
        cursor: Option<&'a str>,
    ) -> BoxFuture<'a, Result<Option<RemotePage>>> {
        let (_, _, _) = (connect, text, cursor);
        Box::pin(async { Ok(None) })
    }

    /// The connector's OAuth flow, for the connectors that connect through OAuth.
    fn oauth(&self) -> Option<&dyn OAuth> {
        None
    }
}

/// A registered connector, without its type.
pub(crate) trait DynConnector: fmt::Debug + Send + Sync {
    fn name(&self) -> &'static str;
    fn info(&self) -> ConnectorInfo;
    fn capabilities(&self) -> Capabilities;
    fn identity(&self) -> Identity;
    fn feeds(&self) -> &'static [&'static str];
    fn list<'a>(
        &'a self,
        connect: &'a Connect,
        folder: Option<&'a str>,
        cursor: Option<&'a str>,
    ) -> BoxFuture<'a, Result<RemotePage>>;
    fn stat<'a>(&'a self, connect: &'a Connect, id: &'a str) -> BoxFuture<'a, Result<Option<RemoteItem>>>;
    fn read<'a>(&'a self, connect: &'a Connect, id: &'a str) -> BoxFuture<'a, Result<Vec<u8>>>;
    fn thumbnail<'a>(
        &'a self,
        connect: &'a Connect,
        id: &'a str,
        size: Option<u32>,
    ) -> BoxFuture<'a, Result<Option<Vec<u8>>>>;
    fn changes<'a>(&'a self, connect: &'a Connect, cursor: Option<&'a str>) -> BoxFuture<'a, Result<Option<Changes>>>;
    fn feed<'a>(
        &'a self,
        connect: &'a Connect,
        name: &'a str,
        cursor: Option<&'a str>,
    ) -> BoxFuture<'a, Result<Option<RemotePage>>>;
    fn search<'a>(
        &'a self,
        connect: &'a Connect,
        text: &'a str,
        cursor: Option<&'a str>,
    ) -> BoxFuture<'a, Result<Option<RemotePage>>>;
    fn oauth(&self) -> Option<&dyn OAuth>;
}

impl<C: Connector> DynConnector for C {
    fn name(&self) -> &'static str {
        C::NAME
    }

    fn info(&self) -> ConnectorInfo {
        ConnectorInfo {
            name: C::NAME,
            label: C::LABEL,
            oauth: self.capabilities().oauth,
            capabilities: self.capabilities().names(),
            config: self.config_fields(),
            credentials: self.credential_fields(),
        }
    }

    fn capabilities(&self) -> Capabilities {
        Connector::capabilities(self)
    }

    fn identity(&self) -> Identity {
        Connector::identity(self)
    }

    fn feeds(&self) -> &'static [&'static str] {
        Connector::feeds(self)
    }

    fn list<'a>(
        &'a self,
        connect: &'a Connect,
        folder: Option<&'a str>,
        cursor: Option<&'a str>,
    ) -> BoxFuture<'a, Result<RemotePage>> {
        Connector::list(self, connect, folder, cursor)
    }

    fn stat<'a>(&'a self, connect: &'a Connect, id: &'a str) -> BoxFuture<'a, Result<Option<RemoteItem>>> {
        Connector::stat(self, connect, id)
    }

    fn read<'a>(&'a self, connect: &'a Connect, id: &'a str) -> BoxFuture<'a, Result<Vec<u8>>> {
        Connector::read(self, connect, id)
    }

    fn thumbnail<'a>(
        &'a self,
        connect: &'a Connect,
        id: &'a str,
        size: Option<u32>,
    ) -> BoxFuture<'a, Result<Option<Vec<u8>>>> {
        Connector::thumbnail(self, connect, id, size)
    }

    fn changes<'a>(&'a self, connect: &'a Connect, cursor: Option<&'a str>) -> BoxFuture<'a, Result<Option<Changes>>> {
        Connector::changes(self, connect, cursor)
    }

    fn feed<'a>(
        &'a self,
        connect: &'a Connect,
        name: &'a str,
        cursor: Option<&'a str>,
    ) -> BoxFuture<'a, Result<Option<RemotePage>>> {
        Connector::feed(self, connect, name, cursor)
    }

    fn search<'a>(
        &'a self,
        connect: &'a Connect,
        text: &'a str,
        cursor: Option<&'a str>,
    ) -> BoxFuture<'a, Result<Option<RemotePage>>> {
        Connector::search(self, connect, text, cursor)
    }

    fn oauth(&self) -> Option<&dyn OAuth> {
        Connector::oauth(self)
    }
}

pub(crate) type SharedConnector = Arc<dyn DynConnector>;

/// The kind of an item, from its name and MIME type, for connectors that don't say.
pub(crate) fn kind_of(mime: Option<&str>, name: &str) -> Kind {
    match mime {
        Some(mime) if !mime.is_empty() => {
            let kind = Kind::of_mime(mime);
            if kind == Kind::Other {
                Kind::of_extension(name.rsplit_once('.').map_or("", |(_, extension)| extension))
            } else {
                kind
            }
        }
        _ => Kind::of_extension(name.rsplit_once('.').map_or("", |(_, extension)| extension)),
    }
}

/// A remote file as the HTTP API returns it: the item of section 9.2, with the connection, a
/// thumbnail URL, and the entry's ID when one exists.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(export))]
pub struct RemoteItemData {
    /// The item.
    #[serde(flatten)]
    pub item: RemoteItem,
    /// The ID of the connection.
    pub connection: String,
    /// The URL of the thumbnail, when the connector has thumbnails.
    pub thumbnail_url: Option<String>,
    /// The ID of the entry of this item, when one exists.
    pub entry_id: Option<String>,
}

/// The connectors that cabinet registers by default, in the order of `GET /connectors`. The
/// file-system connectors are there when the crate is built with the `filesystem` feature.
pub(crate) fn built_in() -> Vec<SharedConnector> {
    #[allow(unused_mut, reason = "the file-system connectors are behind a feature")]
    let mut connectors: Vec<SharedConnector> = vec![
        Arc::new(Graph::new()),
        Arc::new(Google::new()),
        Arc::new(Dropbox::new()),
    ];
    #[cfg(feature = "filesystem")]
    {
        connectors.push(Arc::new(Sftp::new()));
        connectors.push(Arc::new(Ftp::new()));
        connectors.push(Arc::new(Webdav::new()));
        connectors.push(Arc::new(S3::new()));
    }
    connectors
}
