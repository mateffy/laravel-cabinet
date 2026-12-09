//! Using a remote file: the entry, the copy of its bytes, and what a sync does with one entry
//! (sections 9.4 to 9.7).

use laravel::db::{col, values};
use laravel::queue::{Queueable, job};
use serde_json::{Value, json};

use crate::connection::{Connection, ConnectionState, OnChange, OnRemoteDelete, SyncPolicy};
use crate::connectors::{Connect, RemoteItem};
use crate::entry::{Entry, Remote};
use crate::events::{self, Added, Adding, RemoteChange, RemoteSynced};
use crate::file::{LayoutEntry, NewFile, StoredFile};
use crate::folder::{self, Folder};
use crate::registry::Registry;
use crate::tables::{ENTRIES, now, table, timestamp};
use crate::{CabinetConfig, Error, FolderPath, Kind, Result};

/// The largest remote file a copy may have.
pub fn max_remote_bytes() -> u64 {
    CabinetConfig::current()
        .remote_max_megabytes
        .saturating_mul(1024 * 1024)
}

/// Copies one remote entry. The job queues this; `cabinet:sync` calls it when the queue doesn't
/// run. A failure leaves the entry `failed` with `metadata.error` and doesn't fail the job.
#[derive(Debug, Queueable)]
pub struct SyncRemoteEntry {
    /// The entry to copy.
    pub entry_id: String,
}

#[job]
impl SyncRemoteEntry {
    async fn handle(self) -> laravel::Result<()> {
        if let Err(error) = sync_entry(&self.entry_id).await {
            tracing::warn!(entry = %self.entry_id, %error, "cabinet: couldn't copy a remote file");
        }
        Ok(())
    }
}

/// Makes an entry of the remote item `item_id`, in `folder` of the connection's mount, and queues
/// the copy of its bytes. An entry that already exists is used as it is.
pub async fn use_remote(folder: &Folder, connection: &Connection, item_id: &str) -> Result<Entry> {
    let registry = crate::registry::registry().await?;
    let target = folder.path();
    if target != &connection.mount && !target.is_within(&connection.mount) {
        return Err(Error::Rejected(format!(
            "`{target}` isn't inside the mount `{}`",
            connection.mount
        )));
    }
    if let Some(existing) = entry_of(connection, item_id).await? {
        return Ok(existing);
    }
    let connector = registry.connector(&connection.connector)?;
    let connect = Connect::of(connection);
    let item = connector
        .stat(&connect, item_id)
        .await?
        .filter(|item| !item.folder)
        .ok_or_else(|| Error::Rejected(format!("no remote file `{item_id}`")))?;

    let adding = registry
        .hooks
        .adding(Adding {
            folder: target.clone(),
            name: item.name.clone(),
            kind: item.kind,
            source: connection.connector.clone(),
            size: item.size,
            mime: item.mime.clone(),
            app: None,
        })
        .await?;
    connection
        .rules_at(&adding.folder)
        .await?
        .allows(item.kind, &connection.connector, item.size)
        .map_err(Error::Rejected)?;

    let entry = insert(
        &registry,
        connection,
        &adding,
        &item,
        connector.capabilities().thumbnails,
    )
    .await?;
    events::dispatch(Added { entry: entry.clone() }).await;
    SyncRemoteEntry {
        entry_id: entry.id.clone(),
    }
    .dispatch()
    .await?;
    Ok(entry)
}

/// Copies the bytes of the remote entry `entry_id`, when the remote version differs too.
pub async fn sync_entry(entry_id: &str) -> Result<Option<Entry>> {
    let entry = Entry::find_or_fail(entry_id).await?;
    let Some(remote) = entry.remote.clone() else {
        return Ok(None);
    };
    if copy_pending(entry_id).await? {
        return Ok(Some(Entry::find_or_fail(entry_id).await?));
    }
    if entry.external_id.is_some() {
        let connection = Connection::find_or_fail(&remote.connection_id).await?;
        apply_deletion(&entry, &policy_of(&connection, &entry)).await?;
    }
    Ok(None)
}

/// Copies the bytes of `entry_id`, whatever its sync state. `false` when the remote item is gone
/// or the entry has no remote. A failure is recorded on the entry, and returned.
pub(crate) async fn copy_pending(entry_id: &str) -> Result<bool> {
    let entry = Entry::find_or_fail(entry_id).await?;
    let Some(remote) = entry.remote.clone() else {
        return Ok(false);
    };
    let connection = Connection::find_or_fail(&remote.connection_id).await?;
    let registry = crate::registry::registry().await?;
    let connector = registry.connector(&connection.connector)?;
    let connect = Connect::of(&connection);
    let Some(external_id) = entry.external_id.clone() else {
        return Ok(false);
    };
    match connector.stat(&connect, &external_id).await {
        Ok(Some(item)) => match copy(&registry, &connection, connector.as_ref(), &connect, &entry, &item).await {
            Ok(_) => Ok(true),
            Err(error) => {
                record_failure(&connection, &entry, &error).await?;
                Err(error)
            }
        },
        Ok(None) => Ok(false),
        Err(error) => {
            record_failure(&connection, &entry, &error).await?;
            Err(error)
        }
    }
}

/// Makes a remote entry local. A pending entry is copied first, so the local entry has the bytes
/// of the remote file, as the PHP package does. A remote item that is gone leaves the entry
/// local without bytes.
pub(crate) async fn detach_entry(entry: Entry) -> Result<RemoteChange> {
    if entry.remote.is_none() {
        return Ok(RemoteChange::Detached);
    }
    if entry.file.is_none() {
        copy_pending(&entry.id).await?;
    }
    let entry = Entry::find_or_fail(&entry.id).await?;
    crate::connection::detach(entry).await?;
    Ok(RemoteChange::Detached)
}

/// Makes remote entries local, for the `detach` action and the removal of a connection.
pub(crate) async fn detach_entries(entries: Vec<Entry>) -> Result<Vec<Entry>> {
    let mut detached = Vec::with_capacity(entries.len());
    for entry in entries {
        detach_entry(entry.clone()).await?;
        detached.push(Entry::find_or_fail(&entry.id).await?);
    }
    Ok(detached)
}

/// Asks the connector about a remote entry again. When the version changed and the policy says
/// `update`, cabinet copies the bytes again. A missing item follows the delete policy.
pub async fn refresh_entry(entry_id: &str) -> Result<Option<Entry>> {
    let entry = Entry::find_or_fail(entry_id).await?;
    let Some(remote) = entry.remote.clone() else {
        return Ok(None);
    };
    let connection = Connection::find_or_fail(&remote.connection_id).await?;
    let registry = crate::registry::registry().await?;
    let connector = registry.connector(&connection.connector)?;
    let connect = Connect::of(&connection);
    let Some(external_id) = entry.external_id.clone() else {
        return Ok(None);
    };
    let item = match connector.stat(&connect, &external_id).await {
        Ok(Some(item)) => item,
        Ok(None) => {
            apply_deletion(&entry, &policy_of(&connection, &entry)).await?;
            return Ok(None);
        }
        Err(error) => {
            record_failure(&connection, &entry, &error).await?;
            return Err(error);
        }
    };
    let unchanged = item.version.is_some() && item.version == remote.version;
    if unchanged {
        return Ok(None);
    }
    if policy_of(&connection, &entry).on_change == OnChange::Keep {
        return Ok(None);
    }
    apply_item(&connection, &item).await
}

/// Copies `item` into the entry of `(connection, item.id)`, when there is one and the policy says
/// `update`. The change is announced as [`RemoteChange::Updated`].
pub(crate) async fn apply_item(connection: &Connection, item: &RemoteItem) -> Result<Option<Entry>> {
    let Some(entry) = entry_of(connection, &item.id).await? else {
        return Ok(None);
    };
    let policy = policy_of(connection, &entry);
    if policy.on_change == OnChange::Keep {
        return Ok(None);
    }
    let unchanged = item.version.is_some()
        && item.version == entry.remote.as_ref().and_then(|remote| remote.version.clone())
        && entry.remote.as_ref().and_then(|remote| remote.state.as_deref()) == Some("ready");
    if unchanged {
        return Ok(None);
    }
    let registry = crate::registry::registry().await?;
    let connector = registry.connector(&connection.connector)?;
    let connect = Connect::of(connection);
    match copy(&registry, connection, connector.as_ref(), &connect, &entry, item).await {
        Ok(entry) => {
            events::dispatch(RemoteSynced {
                entry: entry.clone(),
                change: RemoteChange::Updated,
            })
            .await;
            Ok(Some(entry))
        }
        Err(error) => {
            record_failure(connection, &entry, &error).await?;
            Err(error)
        }
    }
}

/// Makes a local entry of each remote entry, in `folder`: a copy of the bytes that stays when the
/// remote system changes. Entries without a copy are synced first.
pub async fn copy_to_cabinet(mut entries: Vec<Entry>, folder: &FolderPath) -> Result<Vec<Entry>> {
    let mut made = Vec::with_capacity(entries.len());
    for entry in &mut entries {
        if entry.file.is_none() {
            sync_entry(&entry.id).await?;
            *entry = Entry::find_or_fail(&entry.id).await?;
        }
        if entry.file.is_none() {
            return Err(Error::Conflict(format!("`{}` has no copy yet", entry.name)));
        }
        made.push(entry.duplicate_to(folder).await?);
    }
    Ok(made)
}

/// Applies the delete policy of the connection or the entry to a remote item that is gone, and
/// gives the change that it applied.
pub(crate) async fn apply_deletion(entry: &Entry, policy: &SyncPolicy) -> Result<RemoteChange> {
    let registry = crate::registry::registry().await?;
    match policy.on_delete {
        OnRemoteDelete::Keep => mark_missing(entry).await,
        OnRemoteDelete::Detach => detach_entry(entry.clone()).await,
        OnRemoteDelete::Delete => {
            let restrict = crate::references::check_restrict(&registry, std::slice::from_ref(entry))
                .await
                .is_err();
            if restrict {
                return mark_missing(entry).await;
            }
            entry.clone().delete_now().await?;
            events::dispatch(RemoteSynced {
                entry: entry.clone(),
                change: RemoteChange::Deleted,
            })
            .await;
            Ok(RemoteChange::Deleted)
        }
    }
}

/// The policy of an entry: its own, or the connection's.
pub(crate) fn policy_of(connection: &Connection, entry: &Entry) -> SyncPolicy {
    entry
        .remote
        .as_ref()
        .and_then(|remote| remote.policy.as_ref())
        .and_then(|policy| serde_json::from_value(policy.clone()).ok())
        .unwrap_or(connection.policy)
}

/// Sets `missing` and tells the app.
async fn mark_missing(entry: &Entry) -> Result<RemoteChange> {
    set_state(entry, "missing").await?;
    events::dispatch(RemoteSynced {
        entry: entry.clone(),
        change: RemoteChange::Missing,
    })
    .await;
    Ok(RemoteChange::Missing)
}

/// Records a failure in `metadata.error`, with how often cabinet tried.
async fn record_failure(connection: &Connection, entry: &Entry, error: &Error) -> Result<()> {
    if let Error::Unauthorized(message) = error {
        let mut connection = connection.clone();
        connection
            .set_state(ConnectionState::Failed, Some(message.clone()))
            .await?;
    }
    let attempts = entry
        .metadata
        .pointer("/error/attempts")
        .and_then(Value::as_i64)
        .unwrap_or(0)
        + 1;
    let mut metadata = entry.metadata.clone();
    if let Some(object) = metadata.as_object_mut() {
        object.insert(
            "error".to_owned(),
            json!({ "message": error.to_string(), "attempts": attempts }),
        );
    }
    update_entry(
        &entry.id,
        values! { metadata: &metadata, sync_state: "failed", updated_at: now() },
    )
    .await?;
    Ok(())
}

/// How often cabinet tried to copy the entry.
pub(crate) fn attempts(entry: &Entry) -> i64 {
    entry
        .metadata
        .pointer("/error/attempts")
        .and_then(Value::as_i64)
        .unwrap_or(0)
}

async fn set_state(entry: &Entry, state: &str) -> Result<()> {
    update_entry(&entry.id, values! { sync_state: state, updated_at: now() }).await
}

/// Copies the bytes of `item` into `entry` and sets it `ready`.
async fn copy(
    registry: &Registry,
    connection: &Connection,
    connector: &dyn crate::connectors::DynConnector,
    connect: &Connect,
    entry: &Entry,
    item: &RemoteItem,
) -> Result<Entry> {
    let max = max_remote_bytes();
    if let Some(size) = item.size
        && size > max
    {
        return Err(Error::Rejected(format!(
            "this remote file is larger than CABINET_REMOTE_MAX_MEGABYTES ({} MB)",
            max / 1024 / 1024
        )));
    }
    let bytes = connector.read(connect, &item.id).await?;
    let size = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    if size > max {
        return Err(Error::Rejected(format!(
            "this remote file is larger than CABINET_REMOTE_MAX_MEGABYTES ({} MB)",
            max / 1024 / 1024
        )));
    }
    if let Some(expected) = item.size
        && expected != size
    {
        return Err(Error::Connector(format!(
            "the remote file changed while copying: {size} bytes, not {expected}"
        )));
    }
    let name = crate::file::clean_file_name(&item.name);
    let mime = crate::file::mime_of(&bytes[..bytes.len().min(crate::file::SNIFF_BYTES)], &name);
    let kind = registry.kind_of(mime, &name);
    if item.kind != Kind::Other && kind != item.kind {
        return Err(Error::Connector(format!(
            "the remote file is {kind}, not {}",
            item.kind
        )));
    }

    let new_file = NewFile::of_bytes(registry, &name, &bytes);
    let location = crate::tables::location(None)?;
    let layout = LayoutEntry {
        id: &entry.id,
        folder: &entry.folder,
        name: &name,
        kind,
    };
    if let Some(old) = &entry.file {
        old.delete(&entry.id).await.ok();
    }
    let stored: StoredFile = StoredFile::store_bytes(registry, &location, &layout, bytes, &new_file).await?;
    let variants = serde_json::to_value(&stored.variants)?;
    let mut metadata = entry.metadata.clone();
    if let Some(object) = metadata.as_object_mut() {
        object.remove("error");
        object.insert(
            "info".to_owned(),
            info_of(item, connection, connector.capabilities().thumbnails),
        );
    }
    update_entry(
        &entry.id,
        values! {
            name: &name,
            kind: kind.as_str(),
            disk: &stored.disk,
            path: &stored.path,
            mime: &stored.mime,
            size: i64::try_from(stored.size).unwrap_or(i64::MAX),
            checksum: &stored.checksum,
            variants: variants,
            version: item.version.as_deref(),
            sync_state: "ready",
            synced_at: now(),
            metadata: &metadata,
            updated_at: now(),
        },
    )
    .await?;
    let mut entry = Entry::find_or_fail(&entry.id).await?;
    for definition in &registry.variants {
        if let Some(transformer) = registry.transformer.as_ref() {
            crate::transform::ensure(registry, &mut entry, definition, transformer).await?;
        }
    }
    Ok(entry)
}

/// What `metadata.info` holds for a remote item: its name, its page, and its thumbnail.
pub(crate) fn info_of(item: &RemoteItem, connection: &Connection, thumbnails: bool) -> Value {
    json!({
        "title": item.name,
        "url": item.web_url,
        "thumbnail": thumbnails.then(|| thumbnail_url(connection, &item.id)),
    })
}

/// The URL of a connector thumbnail, for an item that has one.
pub(crate) fn thumbnail_url(connection: &Connection, item_id: &str) -> String {
    crate::entry::api_url(
        &CabinetConfig::current(),
        &format!("connections/{}/thumbnails/{item_id}", connection.id),
    )
}

/// The entry of `(connection, external_id)`, when one exists.
pub(crate) async fn entry_of(connection: &Connection, external_id: &str) -> Result<Option<Entry>> {
    crate::entry::query(col("connection_id").eq(connection.id.as_str()) & col("external_id").eq(external_id))
        .await
        .map(|mut entries| entries.pop())
}

async fn insert(
    registry: &Registry,
    connection: &Connection,
    adding: &Adding,
    item: &RemoteItem,
    thumbnails: bool,
) -> Result<Entry> {
    let name = folder::entry_name(&adding.name);
    folder::index(registry, &adding.folder).await?;
    let id = crate::tables::new_id();
    let position = folder::next_position(&adding.folder).await?;
    let mut metadata = json!({ "info": info_of(item, connection, thumbnails) });
    if let (Some(app), Some(object)) = (adding.app.clone(), metadata.as_object_mut()) {
        object.insert("app".to_owned(), app);
    }
    let now = now();
    table(ENTRIES)
        .insert(values! {
            id: &id,
            folder: adding.folder.as_str(),
            name: &name,
            kind: item.kind.as_str(),
            source: &connection.connector,
            position: position,
            mime: item.mime.as_deref(),
            size: item.size.and_then(|size| i64::try_from(size).ok()),
            external_id: &item.id,
            connection_id: connection.id.as_str(),
            version: item.version.as_deref(),
            sync_state: "pending",
            metadata: &metadata,
            created_at: now,
            updated_at: now,
        })
        .await?;
    Ok(Entry {
        id,
        folder: adding.folder.clone(),
        name,
        kind: item.kind,
        source: connection.connector.clone(),
        position,
        file: None,
        external_id: Some(item.id.clone()),
        record: None,
        remote: Some(Remote {
            connection_id: connection.id.clone(),
            version: item.version.clone(),
            state: Some("pending".to_owned()),
            synced_at: None,
            policy: None,
        }),
        metadata,
        created_at: timestamp(now),
        updated_at: timestamp(now),
    })
}

async fn update_entry(id: &str, update: laravel::db::Values) -> Result<()> {
    table(ENTRIES).filter(col("id").eq(id)).update(update).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::connection::{ConnectionState, NewConnection, SyncPolicy};
    use laravel::storage;
    use serde_json::{Map, json};

    fn connection(mount: &str) -> Connection {
        Connection {
            id: "01jconnection".to_owned(),
            connector: "graph".to_owned(),
            name: "Graph".to_owned(),
            mount: FolderPath::parse(mount).unwrap(),
            owner: None,
            config: Map::new(),
            credentials: None,
            rules: None,
            policy: SyncPolicy::default(),
            state: ConnectionState::Active,
            error: None,
            cursor: None,
            synced_at: None,
            created_at: crate::Timestamp::UNIX_EPOCH,
            updated_at: crate::Timestamp::UNIX_EPOCH,
        }
    }

    #[test]
    fn local_entries_have_nothing_remote_to_do() {
        crate::test_support::in_app(async || {
            let _disk = storage::fake("local").unwrap();
            let folder = Folder::parse("remote-test").unwrap();
            let local = folder.add_bytes("a.txt", "text").await.unwrap();

            assert!(sync_entry(&local.id).await.unwrap().is_none());
            assert!(refresh_entry(&local.id).await.unwrap().is_none());
            assert!(!copy_pending(&local.id).await.unwrap());
            let change = detach_entry(local.clone()).await.unwrap();
            assert_eq!(change, RemoteChange::Detached);
            assert_eq!(max_remote_bytes(), 100 * 1024 * 1024);

            let connection = connection("connections/graph");
            let error = use_remote(&Folder::parse("outside").unwrap(), &connection, "i")
                .await
                .unwrap_err();
            assert!(matches!(&error, Error::Rejected(message) if message.contains("isn't inside the mount")));
        });
    }

    #[test]
    fn a_remote_entry_without_an_external_id_is_left_alone() {
        crate::test_support::in_app(async || {
            let _disk = storage::fake("local").unwrap();
            let folder = Folder::parse("remote-test-2").unwrap();
            let local = folder.add_bytes("a.txt", "text").await.unwrap();
            let registered = Connection::create(NewConnection {
                connector: "graph".to_owned(),
                name: "Graph".to_owned(),
                mount: "connections/graph".to_owned(),
                owner: None,
                config: Map::new(),
                credentials: json!({ "access_token": "token" })
                    .as_object()
                    .cloned()
                    .unwrap_or_default(),
                rules: None,
                policy: SyncPolicy::default(),
            })
            .await
            .unwrap();
            table(ENTRIES)
                .filter(col("id").eq(local.id.as_str()))
                .update(values! {
                    connection_id: registered.id.as_str(),
                    sync_state: "pending",
                    external_id: Option::<String>::None,
                })
                .await
                .unwrap();
            assert!(!copy_pending(&local.id).await.unwrap());
            assert!(refresh_entry(&local.id).await.unwrap().is_none());
        });
    }

    #[test]
    fn an_entry_policy_can_override_the_connection() {
        let connection = connection("connections/graph");
        let mut entry = Entry {
            id: "01jentry".to_owned(),
            folder: FolderPath::root(),
            name: "a.txt".to_owned(),
            kind: Kind::Other,
            source: "graph".to_owned(),
            position: 0,
            file: None,
            external_id: None,
            record: None,
            remote: None,
            metadata: Value::Null,
            created_at: crate::Timestamp::UNIX_EPOCH,
            updated_at: crate::Timestamp::UNIX_EPOCH,
        };
        entry.remote = Some(Remote {
            connection_id: connection.id.clone(),
            version: None,
            state: Some("ready".to_owned()),
            synced_at: None,
            policy: Some(json!({ "on_change": "keep", "on_delete": "detach" })),
        });
        let policy = policy_of(&connection, &entry);
        assert_eq!(policy.on_change, OnChange::Keep);
        assert_eq!(policy.on_delete, OnRemoteDelete::Detach);
    }
}
