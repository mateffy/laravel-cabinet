//! `cabinet:sync`: the changes of every active connection, the copies of the entries in `pending`,
//! and another try for the entries in `failed` with fewer than five attempts (section 9.7).

use laravel::db::col;
use laravel::queue::{Queueable, job};

use crate::connection::{Connection, ConnectionState};
use crate::connectors::Connect;
use crate::events::RemoteChange;
use crate::remote::{self, attempts, policy_of};
use crate::{Error, Result};

/// How often cabinet tries to copy a failed entry.
pub const MAX_ATTEMPTS: i64 = 5;

/// What one sync did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SyncSummary {
    /// The connections that were synced.
    pub connections: usize,
    /// The entries whose bytes were copied again.
    pub updated: usize,
    /// The entries whose remote item is gone, kept as they are.
    pub missing: usize,
    /// The entries that became local entries.
    pub detached: usize,
    /// The entries that were deleted.
    pub deleted: usize,
    /// The entries that were copied for the first time.
    pub copied: usize,
    /// The entries whose copy failed.
    pub failed: usize,
}

impl SyncSummary {
    fn absorb(&mut self, other: &Self) {
        self.connections += other.connections;
        self.updated += other.updated;
        self.missing += other.missing;
        self.detached += other.detached;
        self.deleted += other.deleted;
        self.copied += other.copied;
        self.failed += other.failed;
    }
}

/// Syncs one connection, for `POST /connections/{id}/sync`.
#[derive(Debug, Queueable)]
pub struct SyncConnection {
    /// The connection to sync.
    pub connection_id: String,
}

#[job]
impl SyncConnection {
    async fn handle(self) -> laravel::Result<()> {
        if let Err(error) = sync_connection(&self.connection_id).await {
            tracing::warn!(connection = %self.connection_id, %error, "cabinet: couldn't sync a connection");
        }
        Ok(())
    }
}

/// Syncs every active connection, and copies what waits.
pub async fn all() -> Result<SyncSummary> {
    let mut summary = SyncSummary::default();
    for connection in Connection::all().await? {
        if connection.state != ConnectionState::Active {
            continue;
        }
        // One connection that can't be reached doesn't stop the others; its entries keep their
        // error, and the next run tries again.
        match sync_connection(&connection.id).await {
            Ok(one) => summary.absorb(&one),
            Err(error) => tracing::warn!(connection = %connection.id, %error, "cabinet: couldn't sync a connection"),
        }
    }
    let (copied, failed) = copy_waiting().await?;
    summary.copied += copied;
    summary.failed += failed;
    Ok(summary)
}

/// Syncs one connection: the changes since its cursor, or a `stat` of each of its entries. A
/// connection that can't be reached gets the state `failed`, and its entries keep their copies.
pub async fn sync_connection(id: &str) -> Result<SyncSummary> {
    let mut connection = Connection::find_or_fail(id).await?;
    let mut summary = SyncSummary {
        connections: 1,
        ..SyncSummary::default()
    };
    let registry = crate::registry::registry().await?;
    let result = run(&mut connection, &mut summary, &registry).await;
    match result {
        Ok(()) => {
            // A sync that worked clears an earlier failure, as the PHP package does.
            connection.set_state(ConnectionState::Active, None).await?;
            connection.set_synced_at().await?;
            Ok(summary)
        }
        // Only an authentication failure marks the connection `failed`, as section 9.7 says. Any
        // other error is left to the caller and the entry that recorded it.
        Err(Error::Unauthorized(message)) => {
            connection.set_state(ConnectionState::Failed, Some(message)).await?;
            Ok(summary)
        }
        Err(error) => Err(error),
    }
}

async fn run(
    connection: &mut Connection,
    summary: &mut SyncSummary,
    registry: &crate::registry::Registry,
) -> Result<()> {
    let connector = registry.connector(&connection.connector)?.clone();
    let connect = Connect::of(connection);
    if connector.capabilities().changes
        && let Some(changes) = connector.changes(&connect, connection.cursor.as_deref()).await?
    {
        for item in &changes.changed {
            if remote::apply_item(connection, item).await?.is_some() {
                summary.updated += 1;
            }
        }
        for external_id in &changes.deleted {
            if let Some(entry) = remote::entry_of(connection, external_id).await? {
                count(
                    summary,
                    remote::apply_deletion(&entry, &policy_of(connection, &entry)).await?,
                );
            }
        }
        connection.set_cursor(changes.cursor).await?;
        return Ok(());
    }

    let mut offset = 0;
    loop {
        let entries = connection.entries_page(offset, 100).await?;
        if entries.is_empty() {
            break;
        }
        for entry in &entries {
            let Some(external_id) = entry.external_id.as_deref() else {
                continue;
            };
            match connector.stat(&connect, external_id).await? {
                Some(item) => {
                    if remote::apply_item(connection, &item).await?.is_some() {
                        summary.updated += 1;
                    }
                }
                None => {
                    count(
                        summary,
                        remote::apply_deletion(entry, &policy_of(connection, entry)).await?,
                    );
                }
            }
        }
        offset += 100;
    }
    Ok(())
}

/// The entries of every active connection that wait for their bytes: the `pending` ones, and the
/// `failed` ones that cabinet tried fewer than [`MAX_ATTEMPTS`] times.
pub async fn copy_waiting() -> Result<(usize, usize)> {
    let waiting = crate::entry::query(
        col("connection_id").is_not_null() & (col("sync_state").eq("pending") | col("sync_state").eq("failed")),
    )
    .await?;
    let mut copied = 0;
    let mut failed = 0;
    for entry in waiting {
        if entry.remote.as_ref().and_then(|remote| remote.state.as_deref()) == Some("failed")
            && attempts(&entry) >= MAX_ATTEMPTS
        {
            continue;
        }
        if let Some(connection_id) = entry.remote.as_ref().map(|remote| remote.connection_id.clone())
            && let Some(connection) = Connection::find(&connection_id).await?
            && connection.state == ConnectionState::Active
        {
            match remote::sync_entry(&entry.id).await {
                Ok(Some(_)) => copied += 1,
                Ok(None) => {}
                Err(Error::Unauthorized(message)) => {
                    let mut connection = connection;
                    connection.set_state(ConnectionState::Failed, Some(message)).await?;
                    failed += 1;
                }
                Err(_) => failed += 1,
            }
        }
    }
    Ok((copied, failed))
}

fn count(summary: &mut SyncSummary, change: RemoteChange) {
    match change {
        RemoteChange::Updated => summary.updated += 1,
        RemoteChange::Missing => summary.missing += 1,
        RemoteChange::Detached => summary.detached += 1,
        RemoteChange::Deleted => summary.deleted += 1,
    }
}
