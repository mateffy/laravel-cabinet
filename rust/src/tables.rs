use laravel::db;
use laravel::storage::{self, Disk};

use crate::{CabinetConfig, Result};

pub(crate) const FILES: &str = "cabinet_files";
pub(crate) const ENTRIES: &str = "cabinet_entries";
pub(crate) const FOLDERS: &str = "cabinet_folders";

/// A query on one of cabinet's tables, on `CABINET_CONNECTION` if it's set.
pub(crate) fn table(name: &'static str) -> db::Builder {
    let connection = CabinetConfig::current().connection;
    let query = db::table(name);
    if connection.is_empty() {
        query
    } else {
        query.connection(connection)
    }
}

/// Runs `work` in a transaction on cabinet's connection.
pub(crate) async fn transaction<T, F>(work: F) -> Result<T>
where
    F: AsyncFnOnce() -> Result<T>,
{
    let connection = CabinetConfig::current().connection;
    let connection = if connection.is_empty() {
        db::default_connection()?
    } else {
        db::connection(&connection)?
    };
    let mut outcome = None;
    let result = connection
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

/// The disk that holds cabinet's files, and the directory on it.
pub(crate) fn disk() -> Result<(Disk, String)> {
    let config = CabinetConfig::current();
    let directory = config.directory.trim_matches('/').to_owned();
    #[cfg(feature = "tenants")]
    if let Some(tenant) = crate::tenants::active()? {
        return Ok((tenant.disk, join(&tenant.root, &directory)));
    }
    Ok((storage::disk(&config.disk)?, directory))
}

pub(crate) fn join(directory: &str, rest: &str) -> String {
    match (directory.is_empty(), rest.is_empty()) {
        (true, _) => rest.to_owned(),
        (_, true) => directory.to_owned(),
        _ => format!("{directory}/{rest}"),
    }
}
