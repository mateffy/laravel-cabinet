//! Connections: one account of one connector, shown in the browser as a mount folder. Its
//! credentials are encrypted (section 9.8) and never leave the server.

use std::fmt;

use laravel::db::{self, Condition, col, values};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::connectors::Capabilities;
use crate::credentials;
use crate::events::{self, ConnectionCreated, ConnectionDeleted, ConnectionFailed, RemoteChange, RemoteSynced};
use crate::registry::registry;
use crate::tables::{CONNECTIONS, FOLDERS, now, table, timestamp};
use crate::{Entry, Error, FolderPath, Result, Rules, Timestamp};

/// The values of the `state` column.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(export, rename_all = "snake_case"))]
pub enum ConnectionState {
    /// The connection works.
    Active,
    /// The last sync failed, such as when the account was disconnected.
    Failed,
    /// The user removed the connection; cabinet kept the row for its entries.
    Disconnected,
}

impl ConnectionState {
    /// The value in the database and in JSON.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Failed => "failed",
            Self::Disconnected => "disconnected",
        }
    }

    fn parse(value: &str) -> Self {
        match value {
            "failed" => Self::Failed,
            "disconnected" => Self::Disconnected,
            _ => Self::Active,
        }
    }
}

/// What a sync does with a changed remote item.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(export, rename_all = "snake_case"))]
pub enum OnChange {
    /// Copy the new version.
    #[default]
    Update,
    /// Keep the copy that cabinet has.
    Keep,
}

/// What a sync does when a remote item is gone.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(export, rename_all = "snake_case"))]
pub enum OnRemoteDelete {
    /// Keep the copy of the entry, and set its state to `missing`.
    #[default]
    Keep,
    /// Make the entry a local entry.
    Detach,
    /// Delete the entry, unless a `restrict` reference holds it.
    Delete,
}

/// The sync policy of a connection, or of one entry (section 9.6). An entry's own policy
/// overrides the connection's.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(export))]
pub struct SyncPolicy {
    /// What a changed remote item does.
    pub on_change: OnChange,
    /// What a removed remote item does.
    pub on_delete: OnRemoteDelete,
}

/// One account of one connector.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Connection {
    /// Its ID, a ULID in lowercase.
    pub id: String,
    /// The connector's name, such as `graph`.
    pub connector: String,
    /// The name the browser shows.
    pub name: String,
    /// The folder path of the mount, such as `connections/marketing`.
    pub mount: FolderPath,
    /// The owner of the connection, for connections of one user or one model.
    pub owner: Option<(String, String)>,
    /// The connector settings, such as a site ID or a host. No secrets.
    pub config: Map<String, Value>,
    /// The account's credentials, decrypted. Never in JSON, and never in a queued event.
    #[serde(skip)]
    pub credentials: Option<Map<String, Value>>,
    /// The rules of the mount.
    pub rules: Option<Rules>,
    /// What a sync does with the entries of the connection.
    pub policy: SyncPolicy,
    /// `active`, `failed`, or `disconnected`.
    pub state: ConnectionState,
    /// The last error, for the browser.
    pub error: Option<String>,
    /// The position in the change feed.
    pub cursor: Option<String>,
    /// When cabinet last synced the connection.
    pub synced_at: Option<Timestamp>,
    /// When it was made.
    pub created_at: Timestamp,
    /// When it last changed.
    pub updated_at: Timestamp,
}

#[derive(db::FromRow)]
struct ConnectionRow {
    id: String,
    connector: String,
    name: String,
    mount: String,
    owner_type: Option<String>,
    owner_key: Option<String>,
    config: Value,
    credentials: Option<String>,
    rules: Option<Value>,
    policy: Option<Value>,
    state: String,
    error: Option<String>,
    cursor: Option<String>,
    synced_at: Option<i64>,
    created_at: i64,
    updated_at: i64,
}

const COLUMNS: [&str; 16] = [
    "id",
    "connector",
    "name",
    "mount",
    "owner_type",
    "owner_key",
    "config",
    "credentials",
    "rules",
    "policy",
    "state",
    "error",
    "cursor",
    "synced_at",
    "created_at",
    "updated_at",
];

impl From<ConnectionRow> for Connection {
    fn from(row: ConnectionRow) -> Self {
        let credentials = row.credentials.as_deref().and_then(|stored| {
            credentials::decrypt(stored)
                .inspect_err(|error| tracing::warn!(connection = %row.id, %error, "cabinet: couldn't read credentials"))
                .ok()
        });
        let owner = match (row.owner_type, row.owner_key) {
            (Some(owner_type), Some(owner_key)) => Some((owner_type, owner_key)),
            _ => None,
        };
        Self {
            id: row.id,
            connector: row.connector,
            name: row.name,
            mount: FolderPath::parse(&row.mount).unwrap_or_default(),
            owner,
            config: row.config.as_object().cloned().unwrap_or_default(),
            credentials,
            rules: row.rules.and_then(|rules| serde_json::from_value(rules).ok()),
            policy: row
                .policy
                .and_then(|policy| serde_json::from_value(policy).ok())
                .unwrap_or_default(),
            state: ConnectionState::parse(&row.state),
            error: row.error,
            cursor: row.cursor,
            synced_at: row.synced_at.map(timestamp),
            created_at: timestamp(row.created_at),
            updated_at: timestamp(row.updated_at),
        }
    }
}

impl fmt::Debug for Connection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Connection")
            .field("id", &self.id)
            .field("connector", &self.connector)
            .field("name", &self.name)
            .field("mount", &self.mount)
            .field("state", &self.state)
            .finish_non_exhaustive()
    }
}

/// A connection to make. The credentials are encrypted before they are stored.
#[derive(Debug, Clone)]
pub struct NewConnection {
    /// The connector's name, such as `graph`. It must be registered.
    pub connector: String,
    /// The name the browser shows.
    pub name: String,
    /// The folder path of the mount.
    pub mount: String,
    /// The owner of the connection, if it belongs to one user or model.
    pub owner: Option<(String, String)>,
    /// The connector settings.
    pub config: Map<String, Value>,
    /// The account's credentials, in the clear. They are encrypted before they are stored.
    pub credentials: Map<String, Value>,
    /// The rules of the mount.
    pub rules: Option<Rules>,
    /// What a sync does with the entries of the connection.
    pub policy: SyncPolicy,
}

impl Connection {
    /// The connection with this ID.
    pub async fn find(id: &str) -> Result<Option<Self>> {
        Ok(query(col("id").eq(id)).await?.into_iter().next())
    }

    /// The connection with this ID, or [`Error::ConnectionNotFound`].
    pub async fn find_or_fail(id: &str) -> Result<Self> {
        Self::find(id)
            .await?
            .ok_or_else(|| Error::ConnectionNotFound(id.to_owned()))
    }

    /// Every connection, by name.
    pub async fn all() -> Result<Vec<Self>> {
        query(db::all(Vec::<Condition>::new())).await
    }

    /// The connection whose mount is `path` or holds it.
    pub async fn of_mount(path: &FolderPath) -> Result<Option<Self>> {
        Ok(Self::all()
            .await?
            .into_iter()
            .find(|connection| path == &connection.mount || path.is_within(&connection.mount)))
    }

    /// The children of `path` that are mounts, by name.
    pub(crate) async fn mounts_in(path: &FolderPath) -> Result<Vec<Self>> {
        let mut mounts: Vec<Self> = Self::all()
            .await?
            .into_iter()
            .filter(|connection| connection.mount.parent().as_ref() == Some(path))
            .collect();
        mounts.sort_by_key(|connection| connection.name.to_lowercase());
        Ok(mounts)
    }

    /// Makes a connection. The connector must be registered, the mount must be a free path, and
    /// the credentials are encrypted before they are stored.
    pub async fn create(new: NewConnection) -> Result<Self> {
        let registry = registry().await?;
        let connector = registry.connector(&new.connector)?;
        let name = new.name.trim();
        if name.is_empty() {
            return Err(Error::Rejected("give the connection a name".to_owned()));
        }
        let mount = FolderPath::parse(&new.mount)?;
        mount.writable()?;
        if mount.is_root() {
            return Err(Error::Rejected("a mount can't be the root folder".to_owned()));
        }
        if Self::of_mount(&mount).await?.is_some() {
            return Err(Error::Conflict(format!("a connection is at `{mount}` already")));
        }
        if connector.info().oauth && new.credentials.is_empty() {
            return Err(Error::Rejected(format!(
                "connect `{}` through `/connections/connect/{}`",
                new.connector, new.connector
            )));
        }
        let id = crate::tables::new_id();
        let credentials = (!new.credentials.is_empty())
            .then(|| credentials::encrypt(&new.credentials))
            .transpose()?;
        let (owner_type, owner_key) = match new.owner {
            Some((owner_type, owner_key)) => (Some(owner_type), Some(owner_key)),
            None => (None, None),
        };
        let config = Value::Object(new.config);
        let rules = new.rules.map(serde_json::to_value).transpose()?;
        let policy = serde_json::to_value(new.policy)?;
        let now = now();
        table(CONNECTIONS)
            .insert(values! {
                id: &id,
                connector: &new.connector,
                name: name,
                mount: mount.as_str(),
                owner_type: owner_type,
                owner_key: owner_key,
                config: &config,
                credentials: credentials.as_deref(),
                rules: rules,
                policy: &policy,
                state: ConnectionState::Active.as_str(),
                created_at: now,
                updated_at: now,
            })
            .await?;
        let connection = Self::find_or_fail(&id).await?;
        events::dispatch(ConnectionCreated {
            connection: connection.clone(),
        })
        .await;
        Ok(connection)
    }

    /// Renames the connection, changes its rules, or changes its policy.
    pub async fn update(
        &mut self,
        name: Option<&str>,
        rules: Option<Option<Rules>>,
        policy: Option<SyncPolicy>,
    ) -> Result<()> {
        if let Some(name) = name {
            let name = name.trim();
            if name.is_empty() {
                return Err(Error::Rejected("give the connection a name".to_owned()));
            }
            name.clone_into(&mut self.name);
        }
        if let Some(rules) = rules {
            self.rules = rules;
        }
        if let Some(policy) = policy {
            self.policy = policy;
        }
        let rules = self.rules.clone().map(serde_json::to_value).transpose()?;
        let policy = serde_json::to_value(self.policy)?;
        table(CONNECTIONS)
            .filter(col("id").eq(self.id.as_str()))
            .update(values! {
                name: &self.name,
                rules: rules,
                policy: &policy,
                updated_at: now(),
            })
            .await?;
        self.updated_at = timestamp(now());
        Ok(())
    }

    /// Removes the connection. Its entries become local entries, or are deleted when
    /// `delete_entries` is true.
    pub async fn delete(self, delete_entries: bool) -> Result<()> {
        let entries = self.entries().await?;
        if delete_entries {
            crate::folder::delete_all(entries).await?;
        } else {
            crate::remote::detach_entries(entries).await?;
        }
        table(CONNECTIONS)
            .filter(col("id").eq(self.id.as_str()))
            .delete()
            .await?;
        events::dispatch(ConnectionDeleted { connection: self }).await;
        Ok(())
    }

    /// Stores new credentials, such as a refreshed OAuth token.
    pub async fn set_credentials(&mut self, credentials: Map<String, Value>) -> Result<()> {
        store_credentials(&self.id, credentials.clone()).await?;
        self.credentials = Some(credentials);
        self.updated_at = timestamp(now());
        Ok(())
    }

    /// Sets the state and the error the browser shows. A move to `failed` sends
    /// [`ConnectionFailed`].
    pub async fn set_state(&mut self, state: ConnectionState, error: Option<String>) -> Result<()> {
        table(CONNECTIONS)
            .filter(col("id").eq(self.id.as_str()))
            .update(values! {
                state: state.as_str(),
                error: error.as_deref(),
                updated_at: now(),
            })
            .await?;
        self.state = state;
        self.error.clone_from(&error);
        self.updated_at = timestamp(now());
        if state == ConnectionState::Failed
            && let Some(error) = error
        {
            events::dispatch(ConnectionFailed {
                connection: self.clone(),
                error,
            })
            .await;
        }
        Ok(())
    }

    /// Stores the position in the change feed.
    pub async fn set_cursor(&mut self, cursor: Option<String>) -> Result<()> {
        table(CONNECTIONS)
            .filter(col("id").eq(self.id.as_str()))
            .update(values! { cursor: cursor.as_deref(), updated_at: now() })
            .await?;
        self.cursor = cursor;
        self.updated_at = timestamp(now());
        Ok(())
    }

    /// Records that the connection was synced.
    pub async fn set_synced_at(&mut self) -> Result<()> {
        let now = now();
        table(CONNECTIONS)
            .filter(col("id").eq(self.id.as_str()))
            .update(values! { synced_at: now, updated_at: now })
            .await?;
        self.synced_at = Some(timestamp(now));
        self.updated_at = timestamp(now);
        Ok(())
    }

    /// The entries of the connection, in batches of `limit`.
    pub(crate) async fn entries_page(&self, offset: u64, limit: u64) -> Result<Vec<Entry>> {
        let rows: Vec<crate::entry::EntryRow> = table(crate::tables::ENTRIES)
            .select(crate::entry::COLUMNS)
            .filter(col("connection_id").eq(self.id.as_str()))
            .order_by("position")
            .order_by("id")
            .limit(limit)
            .offset(offset)
            .get()
            .await?;
        Ok(rows.into_iter().map(Entry::from).collect())
    }

    /// Every entry of the connection.
    pub async fn entries(&self) -> Result<Vec<Entry>> {
        crate::entry::query(col("connection_id").eq(self.id.as_str())).await
    }

    /// The rules of `path`, which must be inside the mount: the connection's rules, narrowed by
    /// the stored rules of the folders below the mount.
    pub(crate) async fn rules_at(&self, path: &FolderPath) -> Result<Rules> {
        let mut rules = self.rules.clone().unwrap_or_default();
        let ancestors: Vec<String> = path
            .ancestors()
            .iter()
            .filter(|ancestor| ancestor.is_within(&self.mount) || *ancestor == &self.mount)
            .map(|ancestor| ancestor.as_str().to_owned())
            .collect();
        if ancestors.is_empty() {
            return Ok(rules);
        }
        let mut rows: Vec<(String, Option<Value>)> = table(FOLDERS)
            .select(["path", "rules"])
            .filter(col("path").is_in(&ancestors))
            .get()
            .await?;
        rows.sort_by_key(|(path, _)| path.len());
        for (_, own) in rows {
            if let Some(own) = own.and_then(|value| serde_json::from_value::<Rules>(value).ok()) {
                rules = rules.narrow(&own);
            }
        }
        Ok(rules)
    }

    /// The connection as the HTTP API returns it. It never has credentials.
    pub async fn data(&self) -> Result<ConnectionData> {
        let registry = registry().await?;
        let capabilities = registry
            .connector(&self.connector)
            .map_or_else(|_| Capabilities::default(), |connector| connector.capabilities());
        Ok(ConnectionData {
            id: self.id.clone(),
            connector: self.connector.clone(),
            name: self.name.clone(),
            mount: self.mount.clone(),
            state: self.state,
            error: self.error.clone(),
            synced_at: self.synced_at.map(|at| at.to_string()),
            policy: self.policy,
            rules: self.rules.clone(),
            capabilities: capabilities.names(),
        })
    }
}

/// A connection as the HTTP API returns it. It never has credentials.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(export))]
pub struct ConnectionData {
    /// Its ID.
    pub id: String,
    /// The connector's name.
    pub connector: String,
    /// The name the browser shows.
    pub name: String,
    /// The mount's path.
    #[cfg_attr(feature = "typescript", ts(type = "string"))]
    pub mount: FolderPath,
    /// `active`, `failed`, or `disconnected`.
    pub state: ConnectionState,
    /// The last error, for the browser.
    pub error: Option<String>,
    /// When cabinet last synced the connection, in ISO 8601, UTC.
    pub synced_at: Option<String>,
    /// What a sync does with the entries of the connection.
    pub policy: SyncPolicy,
    /// The rules of the mount.
    pub rules: Option<Rules>,
    /// Which optional connector methods work.
    pub capabilities: Vec<&'static str>,
}

/// Makes an entry local: it keeps its bytes and its folder, and loses its connection.
pub(crate) async fn detach(mut entry: Entry) -> Result<()> {
    if entry.remote.take().is_none() {
        return Ok(());
    }
    table(crate::tables::ENTRIES)
        .filter(col("id").eq(entry.id.as_str()))
        .update(values! {
            source: "disk",
            external_id: Option::<String>::None,
            connection_id: Option::<String>::None,
            version: Option::<String>::None,
            sync_state: Option::<String>::None,
            synced_at: Option::<i64>::None,
            policy: Option::<Value>::None,
            updated_at: now(),
        })
        .await?;
    "disk".clone_into(&mut entry.source);
    entry.external_id = None;
    entry.updated_at = timestamp(now());
    events::dispatch(RemoteSynced {
        entry,
        change: RemoteChange::Detached,
    })
    .await;
    Ok(())
}

/// Stores encrypted credentials for the connection `id`, for the connectors.
pub(crate) async fn store_credentials(id: &str, credentials: Map<String, Value>) -> Result<()> {
    let stored = credentials::encrypt(&credentials)?;
    table(CONNECTIONS)
        .filter(col("id").eq(id))
        .update(values! { credentials: &stored, updated_at: now() })
        .await?;
    Ok(())
}

async fn query(condition: Condition) -> Result<Vec<Connection>> {
    let rows: Vec<ConnectionRow> = table(CONNECTIONS)
        .select(COLUMNS)
        .filter(condition)
        .order_by("name")
        .order_by("id")
        .get()
        .await?;
    Ok(rows.into_iter().map(Connection::from).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Kind;
    use serde_json::json;

    fn new(name: &str, mount: &str) -> NewConnection {
        NewConnection {
            connector: "graph".to_owned(),
            name: name.to_owned(),
            mount: mount.to_owned(),
            owner: None,
            config: Map::new(),
            credentials: json!({ "access_token": "token" })
                .as_object()
                .cloned()
                .unwrap_or_default(),
            rules: None,
            policy: SyncPolicy::default(),
        }
    }

    #[test]
    fn a_connection_keeps_its_owner_and_credentials() {
        crate::test_support::in_app(async || {
            let created = Connection::create(NewConnection {
                owner: Some(("user".to_owned(), "7".to_owned())),
                rules: Some(Rules::new().accepts([Kind::Image])),
                ..new(" Marketing ", "connections/marketing")
            })
            .await
            .unwrap();
            assert_eq!(created.name, "Marketing");
            assert_eq!(created.owner, Some(("user".to_owned(), "7".to_owned())));
            assert!(!format!("{created:?}").contains("token"));

            let mut connection = Connection::find_or_fail(&created.id).await.unwrap();
            connection
                .set_credentials(json!({ "access_token": "new" }).as_object().cloned().unwrap())
                .await
                .unwrap();
            assert_eq!(
                Connection::find_or_fail(&created.id)
                    .await
                    .unwrap()
                    .credentials
                    .unwrap()["access_token"],
                "new"
            );

            table(CONNECTIONS)
                .filter(col("id").eq(created.id.as_str()))
                .update(values! { state: "disconnected" })
                .await
                .unwrap();
            let disconnected = Connection::find_or_fail(&created.id).await.unwrap();
            assert_eq!(disconnected.state, ConnectionState::Disconnected);
            assert_eq!(disconnected.state.as_str(), "disconnected");
            assert!(matches!(
                Connection::find_or_fail("missing").await,
                Err(Error::ConnectionNotFound(_))
            ));
        });
    }

    #[test]
    fn the_rules_of_a_mount_narrow_by_the_folders_inside_it() {
        crate::test_support::in_app(async || {
            let connection = Connection::create(NewConnection {
                rules: Some(Rules::new().accepts([Kind::Image, Kind::Pdf])),
                ..new("Rules", "connections/rules")
            })
            .await
            .unwrap();
            assert_eq!(
                connection.rules_at(&FolderPath::root()).await.unwrap().accepts,
                [Kind::Image, Kind::Pdf]
            );
            assert_eq!(connection.name, "Rules");
        });
    }

    #[test]
    fn a_connection_is_refused_without_a_name_or_a_mount() {
        crate::test_support::in_app(async || {
            let error = Connection::create(new("", "connections/a")).await.unwrap_err();
            assert!(
                matches!(&error, Error::Rejected(message) if message.contains("name")),
                "{error}"
            );
            let error = Connection::create(new("A", "")).await.unwrap_err();
            assert!(
                matches!(&error, Error::Rejected(message) if message.contains("root")),
                "{error}"
            );
            let error = Connection::create(NewConnection {
                credentials: Map::new(),
                ..new("A", "connections/a")
            })
            .await
            .unwrap_err();
            assert!(
                matches!(&error, Error::Rejected(message) if message.contains("connect")),
                "{error}"
            );
        });
    }
}
