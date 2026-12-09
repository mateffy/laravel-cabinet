//! Cabinet's tables, for apps that read or change them directly with the query builder.
//!
//! ```ignore
//! use cabinet::tables::{self, ENTRIES};
//! use laravel::db::col;
//!
//! let pdfs = tables::table(ENTRIES).filter(col("kind").eq("pdf")).count().await?;
//! ```
//!
//! The names are fixed: the PHP package uses the same tables, without a prefix.

use laravel::db::{self, col};
use laravel::storage::{self, Disk};

use crate::{CabinetConfig, Error, Result};

/// The version of the tables, in `cabinet_meta`.
pub const META: &str = "cabinet_meta";
/// User folders: the folders that users and code make at run time.
pub const FOLDERS: &str = "cabinet_folders";
/// Entries, with the file columns of entries that have bytes.
pub const ENTRIES: &str = "cabinet_entries";
/// Uses of entries by models, in roles.
pub const REFERENCES: &str = "cabinet_references";
/// Connections: accounts of connectors, such as `graph` or `dropbox`.
pub const CONNECTIONS: &str = "cabinet_connections";

/// The version of the tables that this cabinet knows. A database with a higher version was
/// migrated by a newer cabinet, and the app refuses to start.
pub const SCHEMA_VERSION: u32 = 2;

/// A query on one of cabinet's tables, on `CABINET_CONNECTION` when it is set.
pub fn table(name: &'static str) -> db::Builder {
    let connection = CabinetConfig::current().connection;
    let query = db::table(name);
    if connection.is_empty() {
        query
    } else {
        query.connection(connection)
    }
}

/// The rows whose `folder` starts with `prefix`. Prefix conditions are case-sensitive on every
/// database and have no wildcards: `substr(column, 1, n) = prefix`, where `n` counts characters.
/// `LIKE` ignores case on SQLite and MySQL, and `_` in a path would match any character.
pub(crate) fn folder_starts_with(prefix: &str) -> db::Condition {
    substr_equals("folder", prefix)
}

/// The rows whose `path` starts with `prefix`, as [`folder_starts_with`].
pub(crate) fn path_starts_with(prefix: &str) -> db::Condition {
    substr_equals("path", prefix)
}

/// `n` is a literal in the SQL: PostgreSQL has no `substr` for a bound `bigint`.
fn substr_equals(column: &'static str, prefix: &str) -> db::Condition {
    let length = prefix.chars().count();
    let start = db::raw!(db::sqlx::AssertSqlSafe(format!("substr({column}, 1, {length})")));
    db::Expr::from(start).eq(prefix)
}

/// Refuses a database that a newer cabinet migrated. The provider runs this check at boot; call
/// it yourself for databases that it doesn't see, such as each tenant's.
pub async fn check_schema() -> Result<()> {
    let connection = connection()?;
    if !connection.schema().has_table(META).await? {
        return Ok(());
    }
    let version: Option<String> = table(META)
        .filter(col("key").eq("schema_version"))
        .value("value")
        .await?;
    match version.and_then(|version| version.trim().parse::<u32>().ok()) {
        Some(version) if version > SCHEMA_VERSION => Err(Error::Laravel(laravel::Error::msg(format!(
            "the cabinet tables have the schema version {version}, and this version of laravel-cabinet knows version {SCHEMA_VERSION} at most: update laravel-cabinet"
        )))),
        _ => Ok(()),
    }
}

fn connection() -> Result<db::AnyConnection> {
    let name = CabinetConfig::current().connection;
    Ok(if name.is_empty() {
        db::default_connection()?
    } else {
        db::connection(&name)?
    })
}

/// Runs `work` in a transaction on cabinet's connection.
pub(crate) async fn transaction<T, F>(work: F) -> Result<T>
where
    F: AsyncFnOnce() -> Result<T>,
{
    let mut outcome = None;
    let result = connection()?
        .transaction(async |_| match work().await {
            Ok(value) => {
                outcome = Some(Ok(value));
                Ok(())
            }
            Err(error) => {
                let message = error.to_string();
                outcome = Some(Err(error));
                Err(laravel::Error::msg(message))
            }
        })
        .await;
    match (outcome, result) {
        (Some(outcome), _) => outcome,
        (None, Err(error)) => Err(error.into()),
        (None, Ok(())) => Err(laravel::Error::msg("the transaction did not run").into()),
    }
}

/// Where new files go: the disk, its name, and the tenant's directory on it.
pub(crate) struct Location {
    pub(crate) disk: Disk,
    pub(crate) disk_name: String,
    /// The tenant's directory, or `""` outside a tenant scope.
    pub(crate) root: String,
}

/// The location for new files on `disk`, a fixed folder's own disk, or on `CABINET_DISK`.
pub(crate) fn location(disk: Option<&str>) -> Result<Location> {
    #[cfg(feature = "tenants")]
    if let Some(tenant) = crate::tenants::active()? {
        let disk_name = disk.map_or(tenant.disk_name, str::to_owned);
        return Ok(Location {
            disk: storage::disk(&disk_name)?,
            disk_name,
            root: tenant.root,
        });
    }
    let disk_name = disk.map_or_else(|| CabinetConfig::current().disk, str::to_owned);
    Ok(Location {
        disk: storage::disk(&disk_name)?,
        disk_name,
        root: String::new(),
    })
}

/// The tenant's directory, or `""` outside a tenant scope.
#[cfg_attr(
    not(feature = "tenants"),
    expect(clippy::unnecessary_wraps, reason = "finding the tenant can fail")
)]
pub(crate) fn root() -> Result<String> {
    #[cfg(feature = "tenants")]
    if let Some(tenant) = crate::tenants::active()? {
        return Ok(tenant.root);
    }
    Ok(String::new())
}

pub(crate) fn join(directory: &str, rest: &str) -> String {
    match (directory.is_empty(), rest.is_empty()) {
        (true, _) => rest.to_owned(),
        (_, true) => directory.to_owned(),
        _ => format!("{directory}/{rest}"),
    }
}

/// The current time in Unix seconds: the format of every time column.
pub(crate) fn now() -> i64 {
    laravel::now().timestamp().as_second()
}

/// A time column as a timestamp.
pub(crate) fn timestamp(seconds: i64) -> crate::Timestamp {
    crate::Timestamp::from_second(seconds).unwrap_or(crate::Timestamp::UNIX_EPOCH)
}

/// A new ID: a ULID in lowercase.
pub(crate) fn new_id() -> String {
    laravel::str::ulid().to_string().to_ascii_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joins_paths_and_names_a_connection() {
        assert_eq!(join("", "a"), "a");
        assert_eq!(join("a", ""), "a");
        assert_eq!(join("a", "b"), "a/b");
    }

    #[test]
    fn an_error_in_a_transaction_is_kept() {
        crate::test_support::in_app(async || {
            let outcome = transaction::<(), _>(async || Err(Error::Rejected("no".to_owned()))).await;
            assert!(matches!(outcome, Err(Error::Rejected(message)) if message == "no"));
            let value = transaction(async || Ok(7)).await.unwrap();
            assert_eq!(value, 7);
        });
    }

    #[test]
    fn a_named_connection_is_used() {
        crate::test_support::in_app_with(
            [("DB_CONNECTION", "sqlite"), ("CABINET_CONNECTION", "sqlite")],
            async || {
                assert_eq!(CabinetConfig::current().connection, "sqlite");
                let count: u64 = table(ENTRIES).count().await.unwrap();
                assert_eq!(count, 0);
                assert!(connection().is_ok());
            },
        );
    }

    #[test]
    fn a_timestamp_is_seconds_or_the_epoch() {
        assert_eq!(timestamp(1_700_000_000).as_second(), 1_700_000_000);
        assert_eq!(timestamp(i64::MIN).as_second(), 0);
        assert_ne!(new_id(), "");
    }
}
