//! The file-system connectors `sftp`, `ftp`, `webdav`, and `s3`, over [OpenDAL](https://opendal.apache.org/).
//!
//! Identity is the item's path inside the connection's root, and the version is the etag, or the
//! modified time and the size when the system has no etag. They have no thumbnails and no feeds;
//! `cabinet:sync` polls them with `stat`.

use futures::future::BoxFuture;
use opendal::{Error as OpenDalError, ErrorKind, Operator};

use super::{Connect, Connector, ConnectorField, FieldType, Identity, RemoteItem, RemotePage};
use crate::{Error, Result};

/// SFTP.
#[derive(Debug, Clone, Copy, Default)]
pub struct Sftp;

/// FTP.
#[derive(Debug, Clone, Copy, Default)]
pub struct Ftp;

/// `WebDAV`.
#[derive(Debug, Clone, Copy, Default)]
pub struct Webdav;

/// Amazon S3 and compatible object storage.
#[derive(Debug, Clone, Copy, Default)]
pub struct S3;

/// Which file system a connector talks to. The four protocols behave the same.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Protocol {
    Sftp,
    Ftp,
    Webdav,
    S3,
}

macro_rules! file_system {
    ($type:ident, $protocol:ident, $name:literal, $label:literal) => {
        impl $type {
            /// The connector.
            pub fn new() -> Self {
                Self
            }
        }

        impl Connector for $type {
            const NAME: &'static str = $name;
            const LABEL: &'static str = $label;

            fn identity(&self) -> Identity {
                Identity::Path
            }

            fn config_fields(&self) -> Vec<ConnectorField> {
                Files::new(Protocol::$protocol).config_fields()
            }

            fn credential_fields(&self) -> Vec<ConnectorField> {
                Files::new(Protocol::$protocol).credential_fields()
            }

            fn list<'a>(
                &'a self,
                connect: &'a Connect,
                folder: Option<&'a str>,
                _: Option<&'a str>,
            ) -> BoxFuture<'a, Result<RemotePage>> {
                let files = Files::new(Protocol::$protocol);
                Box::pin(async move { files.list(connect, folder).await })
            }

            fn stat<'a>(&'a self, connect: &'a Connect, id: &'a str) -> BoxFuture<'a, Result<Option<RemoteItem>>> {
                let files = Files::new(Protocol::$protocol);
                Box::pin(async move { files.stat(connect, id).await })
            }

            fn read<'a>(&'a self, connect: &'a Connect, id: &'a str) -> BoxFuture<'a, Result<Vec<u8>>> {
                let files = Files::new(Protocol::$protocol);
                Box::pin(async move { files.read(connect, id).await })
            }
        }
    };
}

file_system!(Sftp, Sftp, "sftp", "SFTP");
file_system!(Ftp, Ftp, "ftp", "FTP");
file_system!(Webdav, Webdav, "webdav", "WebDAV");
file_system!(S3, S3, "s3", "Amazon S3");

/// The shared behavior of the four file-system connectors.
#[derive(Debug, Clone, Copy)]
struct Files {
    protocol: Protocol,
}

impl Files {
    const fn new(protocol: Protocol) -> Self {
        Self { protocol }
    }

    fn config_fields(self) -> Vec<ConnectorField> {
        match self.protocol {
            Protocol::Sftp | Protocol::Ftp => vec![
                ConnectorField::new("host", "Host", FieldType::Text, true),
                ConnectorField::new("port", "Port", FieldType::Number, false),
                ConnectorField::new("username", "User name", FieldType::Text, true),
                ConnectorField::new("root", "Folder on the server", FieldType::Text, false),
            ],
            Protocol::Webdav => vec![
                ConnectorField::new("url", "URL", FieldType::Url, true),
                ConnectorField::new("username", "User name", FieldType::Text, true),
            ],
            Protocol::S3 => vec![
                ConnectorField::new("bucket", "Bucket", FieldType::Text, true),
                ConnectorField::new("region", "Region", FieldType::Text, true),
                ConnectorField::new("endpoint", "Endpoint", FieldType::Url, false),
                ConnectorField::new("root", "Prefix", FieldType::Text, false),
            ],
        }
    }

    fn credential_fields(self) -> Vec<ConnectorField> {
        match self.protocol {
            Protocol::Sftp => vec![
                ConnectorField::new("password", "Password", FieldType::Password, false),
                ConnectorField::new("private_key", "Private key", FieldType::Textarea, false),
            ],
            Protocol::Ftp | Protocol::Webdav => {
                vec![ConnectorField::new("password", "Password", FieldType::Password, true)]
            }
            Protocol::S3 => vec![
                ConnectorField::new("key", "Access key ID", FieldType::Text, true),
                ConnectorField::new("secret", "Secret access key", FieldType::Password, true),
            ],
        }
    }

    /// The scheme and options of the `OpenDAL` operator of `connect`.
    fn options(self, connect: &Connect) -> Result<(&'static str, Vec<(String, String)>)> {
        let mut options: Vec<(String, String)> = Vec::new();
        let mut set = |name: &str, value: Option<String>| {
            if let Some(value) = value.filter(|value| !value.is_empty()) {
                options.push((name.to_owned(), value));
            }
        };
        let scheme = match self.protocol {
            Protocol::Sftp => {
                let host = required(connect, "host")?;
                let port = connect.setting("port").unwrap_or_else(|| "22".to_owned());
                set("endpoint", Some(format!("ssh://{host}:{port}")));
                set("user", connect.setting("username"));
                set("password", connect.credential("password"));
                set("key", connect.credential("private_key"));
                set("root", connect.setting("root"));
                // The app has no known_hosts setting, so accept hosts that aren't listed yet.
                set("known_hosts_strategy", Some("accept".to_owned()));
                "sftp"
            }
            Protocol::Ftp => {
                let host = required(connect, "host")?;
                let port = connect.setting("port").unwrap_or_else(|| "21".to_owned());
                set("endpoint", Some(format!("ftp://{host}:{port}")));
                set("user", connect.setting("username"));
                set("password", connect.credential("password"));
                set("root", connect.setting("root"));
                "ftp"
            }
            Protocol::Webdav => {
                set("endpoint", Some(required(connect, "url")?));
                set("username", connect.setting("username"));
                set("password", connect.credential("password"));
                set("root", connect.setting("root"));
                "webdav"
            }
            Protocol::S3 => {
                set("bucket", Some(required(connect, "bucket")?));
                set("region", Some(required(connect, "region")?));
                set("endpoint", connect.setting("endpoint"));
                set("root", connect.setting("root"));
                set("access_key_id", connect.credential("key"));
                set("secret_access_key", connect.credential("secret"));
                // Only the connection's own credentials: no environment or instance profile.
                set("disable_config_load", Some("true".to_owned()));
                set("disable_ec2_metadata", Some("true".to_owned()));
                "s3"
            }
        };
        Ok((scheme, options))
    }

    fn operator(self, connect: &Connect) -> Result<Operator> {
        let (scheme, options) = self.options(connect)?;
        Operator::via_iter(scheme, options).map_err(|error| map_error(&error))
    }

    async fn list(self, connect: &Connect, folder: Option<&str>) -> Result<RemotePage> {
        let operator = self.operator(connect)?;
        list_with(&operator, folder).await
    }

    async fn stat(self, connect: &Connect, id: &str) -> Result<Option<RemoteItem>> {
        let operator = self.operator(connect)?;
        stat_with(&operator, id).await
    }

    async fn read(self, connect: &Connect, id: &str) -> Result<Vec<u8>> {
        let operator = self.operator(connect)?;
        read_with(&operator, id).await
    }
}

/// One level of the items in `folder`, folders first, as [`Files::list`] returns them.
async fn list_with(operator: &Operator, folder: Option<&str>) -> Result<RemotePage> {
    let path = folder.unwrap_or_default().trim_matches('/');
    // A trailing slash asks OpenDAL for the folder's children, not the folder as an entry.
    let list_path = if path.is_empty() {
        String::new()
    } else {
        format!("{path}/")
    };
    let entries = operator
        .list_with(&list_path)
        .await
        .map_err(|error| map_error(&error))?;
    let mut items: Vec<RemoteItem> = entries
        .into_iter()
        .filter_map(|entry| {
            let child = entry.path().trim_matches('/');
            // One level only: the browser shows the folders and files of this folder.
            if !is_child(path, child) {
                return None;
            }
            Some(item_of(child, entry.metadata()))
        })
        .collect();
    items.sort_by(|a, b| {
        b.folder
            .cmp(&a.folder)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            .then_with(|| a.name.cmp(&b.name))
    });
    // OpenDAL lists a folder in one answer; the file systems have no page cursor.
    Ok(RemotePage { items, cursor: None })
}

/// The item at `id`, or `None` when it doesn't exist, as [`Files::stat`] returns it.
async fn stat_with(operator: &Operator, id: &str) -> Result<Option<RemoteItem>> {
    match operator.stat_with(id).await {
        Ok(metadata) => Ok(Some(item_of(id, &metadata))),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(map_error(&error)),
    }
}

/// The bytes of the item at `id`, as [`Files::read`] returns them.
async fn read_with(operator: &Operator, id: &str) -> Result<Vec<u8>> {
    Ok(operator
        .read_with(id)
        .await
        .map_err(|error| map_error(&error))?
        .to_vec())
}

/// Whether `child` is one level inside `folder`. `OpenDAL` lists everything under a path on some
/// services, so the connector keeps the immediate children only.
fn is_child(folder: &str, child: &str) -> bool {
    let child = child.trim_matches('/');
    if child.is_empty() {
        return false;
    }
    if folder.is_empty() {
        return !child.contains('/');
    }
    child
        .strip_prefix(folder)
        .and_then(|rest| rest.strip_prefix('/'))
        .is_some_and(|rest| !rest.is_empty() && !rest.contains('/'))
}

/// The remote item of an `OpenDAL` path.
fn item_of(path: &str, metadata: &opendal::Metadata) -> RemoteItem {
    let name = path.rsplit('/').next().unwrap_or(path).to_owned();
    let folder = metadata.is_dir();
    let modified = metadata.last_modified().map(|at| at.to_string());
    let size = (!folder).then(|| metadata.content_length());
    let version = if folder {
        None
    } else {
        metadata.etag().map(str::to_owned).or_else(|| {
            modified
                .clone()
                .map(|modified| format!("{modified}:{}", size.unwrap_or_default()))
        })
    };
    let mime = metadata.content_type().map(str::to_owned);
    RemoteItem {
        id: path.to_owned(),
        parent: path.rsplit_once('/').map(|(parent, _)| parent.to_owned()),
        name,
        folder,
        kind: super::kind_of(mime.as_deref(), path),
        mime,
        size,
        version,
        modified,
        web_url: None,
    }
}

fn required(connect: &Connect, name: &str) -> Result<String> {
    connect
        .setting(name)
        .ok_or_else(|| Error::Rejected(format!("the connection needs `{name}`")))
}

/// An `OpenDAL` refusal as a cabinet error: a permission problem is an authentication failure, so
/// the sync marks the connection `failed`.
fn map_error(error: &OpenDalError) -> Error {
    match error.kind() {
        ErrorKind::PermissionDenied => Error::Unauthorized(error.to_string()),
        _ => Error::Connector(error.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn connect(config: &serde_json::Value, credentials: &serde_json::Value) -> Connect {
        let connection = crate::connection::Connection {
            id: "01jf8q".to_owned(),
            connector: "sftp".to_owned(),
            name: "Files".to_owned(),
            mount: crate::FolderPath::parse("connections/files").unwrap(),
            owner: None,
            config: config.as_object().cloned().unwrap_or_default(),
            credentials: Some(credentials.as_object().cloned().unwrap_or_default()),
            rules: None,
            policy: crate::connection::SyncPolicy::default(),
            state: crate::connection::ConnectionState::Active,
            error: None,
            cursor: None,
            synced_at: None,
            created_at: crate::Timestamp::UNIX_EPOCH,
            updated_at: crate::Timestamp::UNIX_EPOCH,
        };
        Connect::of(&connection)
    }

    #[test]
    fn the_protocols_build_their_options() {
        let files = Files::new(Protocol::Sftp);
        let (scheme, options) = files
            .options(&connect(
                &json!({ "host": "files.acme.example", "username": "acme", "root": "/srv" }),
                &json!({ "private_key": "KEY" }),
            ))
            .unwrap();
        assert_eq!(scheme, "sftp");
        assert!(options.contains(&("endpoint".to_owned(), "ssh://files.acme.example:22".to_owned())));
        assert!(options.contains(&("key".to_owned(), "KEY".to_owned())));
        assert!(options.contains(&("known_hosts_strategy".to_owned(), "accept".to_owned())));

        let (scheme, options) = Files::new(Protocol::S3)
            .options(&connect(
                &json!({ "bucket": "acme", "region": "eu-central-1" }),
                &json!({ "key": "AKIA", "secret": "S3CRET" }),
            ))
            .unwrap();
        assert_eq!(scheme, "s3");
        assert!(options.contains(&("access_key_id".to_owned(), "AKIA".to_owned())));
        assert!(options.contains(&("disable_config_load".to_owned(), "true".to_owned())));

        let (scheme, options) = Files::new(Protocol::Ftp)
            .options(&connect(
                &json!({ "host": "ftp.acme.example", "port": "2121", "username": "acme", "root": "/in" }),
                &json!({ "password": "hunter2" }),
            ))
            .unwrap();
        assert_eq!(scheme, "ftp");
        assert!(options.contains(&("endpoint".to_owned(), "ftp://ftp.acme.example:2121".to_owned())));

        let (scheme, _) = Files::new(Protocol::Webdav)
            .options(&connect(
                &json!({ "url": "https://dav.acme.example", "username": "acme" }),
                &json!({ "password": "hunter2" }),
            ))
            .unwrap();
        assert_eq!(scheme, "webdav");
    }

    #[test]
    fn a_missing_setting_is_refused() {
        let error = Files::new(Protocol::Ftp)
            .options(&connect(&json!({}), &json!({ "password": "x" })))
            .expect_err("a host is required")
            .to_string();
        assert!(error.contains("`host`"), "{error}");
    }

    #[test]
    fn only_the_immediate_children_are_listed() {
        assert!(is_child("", "front.jpg"));
        assert!(is_child("", "Campaigns"));
        assert!(!is_child("", "Campaigns/front.jpg"));
        assert!(is_child("Campaigns", "Campaigns/front.jpg"));
        assert!(!is_child("Campaigns", "Campaigns/2026/front.jpg"));
        assert!(!is_child("Campaigns", "Campaigns"));
        assert!(!is_child("Campaigns", "Other/front.jpg"));
        assert!(!is_child("Campaigns", "Campaigns2/front.jpg"));
        assert!(!is_child("", ""));
        assert!(!is_child("Campaigns", ""));
    }

    fn memory() -> Operator {
        Operator::via_iter("memory", Vec::<(String, String)>::new()).unwrap()
    }

    #[test]
    fn lists_one_level_with_folders_first() {
        laravel::testing::__run(async {
            let operator = memory();
            operator.write("Campaigns/front.jpg", "JPEG").await.unwrap();
            operator.write("Campaigns/2026/plan.pdf", "PDF").await.unwrap();
            operator.write("alpha.jpg", "A").await.unwrap();
            operator.write("Beta.jpg", "B").await.unwrap();
            operator.write("A.jpg", "C").await.unwrap();
            let page = list_with(&operator, None).await.unwrap();
            let names: Vec<&str> = page.items.iter().map(|item| item.name.as_str()).collect();
            assert_eq!(names, ["Campaigns", "A.jpg", "alpha.jpg", "Beta.jpg"]);
            assert!(page.items[0].folder);
            assert!(page.cursor.is_none());

            let page = list_with(&operator, Some("Campaigns")).await.unwrap();
            let names: Vec<&str> = page.items.iter().map(|item| item.name.as_str()).collect();
            assert_eq!(names, ["2026", "front.jpg"]);
        });
    }

    #[test]
    fn stats_and_reads_items() {
        laravel::testing::__run(async {
            let operator = memory();
            operator.write("alpha.jpg", "A").await.unwrap();
            let item = stat_with(&operator, "alpha.jpg").await.unwrap().unwrap();
            assert_eq!(item.name, "alpha.jpg");
            assert_eq!(item.size, Some(1));
            assert!(!item.folder);
            assert!(stat_with(&operator, "missing.jpg").await.unwrap().is_none());
            assert_eq!(read_with(&operator, "alpha.jpg").await.unwrap(), b"A");
            assert!(read_with(&operator, "missing.jpg").await.is_err());
        });
    }

    #[test]
    fn a_permission_error_is_an_authentication_failure() {
        let error = map_error(&OpenDalError::new(ErrorKind::PermissionDenied, "not allowed"));
        assert!(matches!(error, Error::Unauthorized(_)), "{error}");
        let error = map_error(&OpenDalError::new(ErrorKind::Unexpected, "boom"));
        assert!(matches!(error, Error::Connector(_)), "{error}");
    }

    #[test]
    fn the_connectors_need_their_settings() {
        let empty = connect(&json!({}), &json!({}));
        for files in [
            Files::new(Protocol::Sftp),
            Files::new(Protocol::Ftp),
            Files::new(Protocol::Webdav),
            Files::new(Protocol::S3),
        ] {
            assert!(laravel::testing::__run(files.list(&empty, None)).is_err());
            assert!(laravel::testing::__run(files.stat(&empty, "a.jpg")).is_err());
            assert!(laravel::testing::__run(files.read(&empty, "a.jpg")).is_err());
        }
    }

    #[test]
    fn an_item_without_an_etag_uses_its_time_and_size() {
        let mut builder = opendal::MetadataBuilder::file(12);
        builder.last_modified(opendal::raw::Timestamp::now());
        let item = item_of("front.jpg", &builder.build());
        assert!(item.version.as_deref().unwrap().ends_with(":12"), "{:?}", item.version);
        assert!(item.modified.is_some());

        let metadata = opendal::MetadataBuilder::dir().build();
        let item = item_of("Campaigns", &metadata);
        assert!(item.folder);
        assert_eq!(item.size, None);
        assert_eq!(item.version, None);
    }

    #[test]
    fn every_file_system_connector_answers() {
        laravel::testing::__run(async {
            let empty = connect(&json!({}), &json!({}));
            macro_rules! check {
                ($type:ident) => {{
                    let connector = $type::new();
                    assert!(!<$type as Connector>::NAME.is_empty());
                    assert_eq!(connector.identity(), Identity::Path);
                    assert!(connector.list(&empty, None, None).await.is_err());
                    assert!(connector.stat(&empty, "a.jpg").await.is_err());
                    assert!(connector.read(&empty, "a.jpg").await.is_err());
                }};
            }
            check!(Sftp);
            check!(Ftp);
            check!(Webdav);
            check!(S3);
            assert_ne!(Sftp::new().config_fields().len(), 0);
            assert_ne!(Sftp::new().credential_fields().len(), 0);
            assert_ne!(Webdav::new().config_fields().len(), 0);
            assert_ne!(S3::new().config_fields().len(), 0);
            assert_eq!(Sftp::NAME, "sftp");
            assert_eq!(Ftp::NAME, "ftp");
            assert_eq!(Webdav::NAME, "webdav");
            assert_eq!(S3::NAME, "s3");
        });
    }

    #[test]
    fn a_sftp_operator_builds_without_connecting() {
        let files = Files::new(Protocol::Sftp);
        assert!(
            files
                .operator(&connect(&json!({ "host": "127.0.0.1" }), &json!({})))
                .is_ok()
        );
    }

    #[test]
    fn an_item_carries_its_version() {
        let mut builder = opendal::MetadataBuilder::file(2048);
        builder.etag("abc123");
        let metadata = builder.build();
        let item = item_of("Campaigns/front.jpg", &metadata);
        assert_eq!(item.id, "Campaigns/front.jpg");
        assert_eq!(item.name, "front.jpg");
        assert_eq!(item.parent.as_deref(), Some("Campaigns"));
        assert_eq!(item.size, Some(2048));
        assert_eq!(item.version.as_deref(), Some("abc123"));
        assert!(!item.folder);
        assert!(item.web_url.is_none());
    }
}
