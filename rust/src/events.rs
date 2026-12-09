//! What happens in cabinet, for listeners and hooks.
//!
//! **After** something happens, cabinet dispatches a Laravel event, such as [`Added`]. Listen to
//! it like to any event of the app; listeners can be queued:
//!
//! ```ignore
//! #[listener]
//! pub async fn log_upload(event: Event<cabinet::events::Added>) {
//!     tracing::info!(entry = %event.entry.id, "added to cabinet");
//! }
//! ```
//!
//! **Before** something happens, cabinet runs the hooks of the provider. A hook can refuse with
//! [`reject`](crate::reject), which the HTTP API answers with a 422, and some hooks can change
//! what happens:
//!
//! ```ignore
//! CabinetServiceProvider::new().before_adding(|mut adding| async move {
//!     if adding.name.ends_with(".exe") {
//!         return Err(cabinet::reject("programs are not allowed"));
//!     }
//!     adding.name = adding.name.to_lowercase();
//!     Ok(adding)
//! })
//! ```

use laravel::event::Event;
use laravel::queue::Queueable;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::connection::Connection;
use crate::references::Reference;
use crate::{Entry, FolderPath, Kind};

/// Before an upload, a link, or a record is saved. A hook can change the name, the folder, and
/// `app`, the app's own metadata. The folder's rules run after the hooks.
#[derive(Debug, Clone, PartialEq)]
pub struct Adding {
    /// The folder it goes into.
    pub folder: FolderPath,
    /// Its name.
    pub name: String,
    /// Its kind. Hooks can't change it.
    pub kind: Kind,
    /// Its source, such as `disk` or `youtube`. Hooks can't change it.
    pub source: String,
    /// Its size in bytes, for a file.
    pub size: Option<u64>,
    /// Its MIME type, for a file.
    pub mime: Option<String>,
    /// The app's own metadata, stored as `metadata.app`.
    pub app: Option<Value>,
}

/// Before an entry is renamed, moved, or reordered. A hook can change the name and the folder.
#[derive(Debug, Clone, PartialEq)]
pub struct Updating {
    /// The entry as it is now.
    pub entry: Entry,
    /// Its new name, or its name.
    pub name: String,
    /// Its new folder, or its folder.
    pub folder: FolderPath,
    /// Its new position, when it is reordered.
    pub position: Option<i64>,
}

/// Before an entry is deleted.
#[derive(Debug, Clone, PartialEq)]
pub struct Deleting {
    /// The entry.
    pub entry: Entry,
}

/// Before an entry gets a reference.
#[derive(Debug, Clone, PartialEq)]
pub struct Referencing {
    /// The entry.
    pub entry: Entry,
    /// The model's type, such as `listing`.
    pub model_type: String,
    /// The model's key.
    pub model_key: String,
    /// The role, such as `cover`.
    pub role: String,
}

/// An upload, a link, or a record was added.
#[derive(Debug, Clone, PartialEq, Event, Queueable)]
pub struct Added {
    /// The new entry.
    pub entry: Entry,
}

/// An entry was renamed, moved, or reordered.
#[derive(Debug, Clone, PartialEq, Event, Queueable)]
pub struct Updated {
    /// The entry after the change.
    pub entry: Entry,
}

/// An entry and its files were deleted.
#[derive(Debug, Clone, PartialEq, Event, Queueable)]
pub struct Deleted {
    /// The entry before it was deleted.
    pub entry: Entry,
}

/// An entry was duplicated.
#[derive(Debug, Clone, PartialEq, Event, Queueable)]
pub struct Duplicated {
    /// The entry that was duplicated.
    pub original: Entry,
    /// The new entry, with its own files.
    pub duplicate: Entry,
}

/// A user folder was made.
#[derive(Debug, Clone, PartialEq, Eq, Event, Queueable)]
pub struct FolderCreated {
    /// Its path.
    pub path: FolderPath,
}

/// A user folder was renamed or moved.
#[derive(Debug, Clone, PartialEq, Eq, Event, Queueable)]
pub struct FolderUpdated {
    /// Its path before.
    pub from: FolderPath,
    /// Its path now.
    pub path: FolderPath,
}

/// A user folder and everything in it were deleted.
#[derive(Debug, Clone, PartialEq, Eq, Event, Queueable)]
pub struct FolderDeleted {
    /// Its path.
    pub path: FolderPath,
}

/// A model got a reference to an entry.
#[derive(Debug, Clone, PartialEq, Eq, Event, Queueable)]
pub struct Referenced {
    /// The new reference.
    pub reference: Reference,
}

/// A reference was removed.
#[derive(Debug, Clone, PartialEq, Eq, Event, Queueable)]
pub struct Unreferenced {
    /// The reference before it was removed.
    pub reference: Reference,
}

/// A variant of an image was made and stored.
#[derive(Debug, Clone, PartialEq, Eq, Event, Queueable)]
pub struct VariantMade {
    /// The entry's ID.
    pub entry_id: String,
    /// The variant's name, such as `thumb`.
    pub variant: String,
    /// Its path on the entry's disk.
    pub path: String,
}

/// What happened to a remote entry during a sync.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RemoteChange {
    /// The remote system has a new version, and cabinet copied it.
    Updated,
    /// The remote item is gone, and the policy keeps the copy.
    Missing,
    /// The entry is no longer remote: it is a local entry now.
    Detached,
    /// The remote item is gone, and the policy deleted the entry.
    Deleted,
}

/// A remote entry changed during a sync: it was updated, went missing, was detached, or was
/// deleted.
#[derive(Debug, Clone, PartialEq, Event, Queueable)]
pub struct RemoteSynced {
    /// The entry as it is now. For `Deleted`, the entry before it was deleted.
    pub entry: Entry,
    /// What happened to it.
    pub change: RemoteChange,
}

/// A connection was made.
#[derive(Debug, Clone, PartialEq, Event, Queueable)]
pub struct ConnectionCreated {
    /// The new connection, without its credentials.
    pub connection: Connection,
}

/// A connection can no longer reach its system, such as when its account was disconnected.
#[derive(Debug, Clone, PartialEq, Event, Queueable)]
pub struct ConnectionFailed {
    /// The connection.
    pub connection: Connection,
    /// Why it failed.
    pub error: String,
}

/// A connection was removed. Its entries were detached or deleted.
#[derive(Debug, Clone, PartialEq, Event, Queueable)]
pub struct ConnectionDeleted {
    /// The connection before it was removed.
    pub connection: Connection,
}

/// Dispatches an after-event. The change has happened already, so a failing listener is reported
/// and doesn't fail the change.
pub(crate) async fn dispatch<E: Send + Sync + 'static>(event: E) {
    if let Err(error) = laravel::event::dispatch(event).await {
        laravel::report(error);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::connection::{ConnectionState, SyncPolicy};
    use crate::tables::now;
    use laravel::queue::Queueable;
    use serde_json::Map;

    fn entry() -> Entry {
        Entry {
            id: "01jentry".to_owned(),
            folder: FolderPath::root(),
            name: "a.txt".to_owned(),
            kind: Kind::Other,
            source: "disk".to_owned(),
            position: 0,
            file: None,
            external_id: None,
            record: None,
            remote: None,
            metadata: Value::Null,
            created_at: crate::Timestamp::UNIX_EPOCH,
            updated_at: crate::Timestamp::UNIX_EPOCH,
        }
    }

    fn connection() -> Connection {
        Connection {
            id: "01jconnection".to_owned(),
            connector: "fake".to_owned(),
            name: "Fake".to_owned(),
            mount: FolderPath::parse("connections/fake").unwrap(),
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

    fn reference() -> Reference {
        Reference {
            id: "01jreference".to_owned(),
            entry_id: "01jentry".to_owned(),
            model_type: "listing".to_owned(),
            model_key: "1".to_owned(),
            role: "cover".to_owned(),
            position: 0,
            created_at: crate::Timestamp::UNIX_EPOCH,
        }
    }

    #[test]
    #[allow(
        clippy::too_many_lines,
        clippy::default_trait_access,
        reason = "one test dispatches every event; ModelRows is not exported"
    )]
    fn every_event_dispatches() {
        crate::test_support::in_app(async || {
            let events = laravel::event::fake();
            let entry = entry();
            let connection = connection();
            let path = FolderPath::parse("a/b").unwrap();

            dispatch(Added { entry: entry.clone() }).await;
            dispatch(Updated { entry: entry.clone() }).await;
            dispatch(Deleted { entry: entry.clone() }).await;
            dispatch(Duplicated {
                original: entry.clone(),
                duplicate: entry.clone(),
            })
            .await;
            dispatch(FolderCreated { path: path.clone() }).await;
            dispatch(FolderUpdated {
                from: path.clone(),
                path: FolderPath::parse("a/c").unwrap(),
            })
            .await;
            dispatch(FolderDeleted { path: path.clone() }).await;
            dispatch(Referenced { reference: reference() }).await;
            dispatch(Unreferenced { reference: reference() }).await;
            dispatch(VariantMade {
                entry_id: entry.id.clone(),
                variant: "thumb".to_owned(),
                path: "thumb.webp".to_owned(),
            })
            .await;
            dispatch(RemoteSynced {
                entry: entry.clone(),
                change: RemoteChange::Updated,
            })
            .await;
            dispatch(ConnectionCreated {
                connection: connection.clone(),
            })
            .await;
            dispatch(ConnectionFailed {
                connection: connection.clone(),
                error: "down".to_owned(),
            })
            .await;
            dispatch(ConnectionDeleted {
                connection: connection.clone(),
            })
            .await;

            events.assert_dispatched::<Added>();
            events.assert_dispatched::<Updated>();
            events.assert_dispatched::<Deleted>();
            events.assert_dispatched::<Duplicated>();
            events.assert_dispatched::<FolderCreated>();
            events.assert_dispatched::<FolderUpdated>();
            events.assert_dispatched::<FolderDeleted>();
            events.assert_dispatched::<Referenced>();
            events.assert_dispatched::<Unreferenced>();
            events.assert_dispatched::<VariantMade>();
            events.assert_dispatched::<RemoteSynced>();
            events.assert_dispatched::<ConnectionCreated>();
            events.assert_dispatched::<ConnectionFailed>();
            events.assert_dispatched::<ConnectionDeleted>();
            assert!(now() > 0);

            // The queued form of each event can be stored for a worker.
            assert!(Added { entry: entry.clone() }.__store(&mut Default::default()).is_ok());
            assert!(
                Updated { entry: entry.clone() }
                    .__store(&mut Default::default())
                    .is_ok()
            );
            assert!(
                Deleted { entry: entry.clone() }
                    .__store(&mut Default::default())
                    .is_ok()
            );
            assert!(
                Duplicated {
                    original: entry.clone(),
                    duplicate: entry.clone()
                }
                .__store(&mut Default::default())
                .is_ok()
            );
            assert!(
                FolderCreated { path: path.clone() }
                    .__store(&mut Default::default())
                    .is_ok()
            );
            assert!(
                FolderUpdated {
                    from: path.clone(),
                    path: path.clone()
                }
                .__store(&mut Default::default())
                .is_ok()
            );
            assert!(
                FolderDeleted { path: path.clone() }
                    .__store(&mut Default::default())
                    .is_ok()
            );
            assert!(
                Referenced { reference: reference() }
                    .__store(&mut Default::default())
                    .is_ok()
            );
            assert!(
                Unreferenced { reference: reference() }
                    .__store(&mut Default::default())
                    .is_ok()
            );
            assert!(
                VariantMade {
                    entry_id: entry.id.clone(),
                    variant: "thumb".to_owned(),
                    path: "thumb.webp".to_owned()
                }
                .__store(&mut Default::default())
                .is_ok()
            );
            assert!(
                RemoteSynced {
                    entry: entry.clone(),
                    change: RemoteChange::Missing
                }
                .__store(&mut Default::default())
                .is_ok()
            );
            assert!(
                ConnectionCreated {
                    connection: connection.clone()
                }
                .__store(&mut Default::default())
                .is_ok()
            );
            assert!(
                ConnectionFailed {
                    connection: connection.clone(),
                    error: "down".to_owned()
                }
                .__store(&mut Default::default())
                .is_ok()
            );
            assert!(
                ConnectionDeleted { connection }
                    .__store(&mut Default::default())
                    .is_ok()
            );
        });
    }
}
