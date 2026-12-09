//! Cabinet with [laravel-tenants](https://laravel-tenants.mateffy.org): each tenant's files in its
//! own directory, and cabinet's tables in each tenant's database.
//!
//! ```ignore
//! laravel::db::migrations!(fn app_tenant_migrations = "database/tenant_migrations");
//!
//! .with_providers(|providers| {
//!     providers.add(TenancyServiceProvider::new(cabinet::tenants::with_migrations(app_tenant_migrations())));
//!     providers.add(CabinetServiceProvider::new().without_migrations() /* … */);
//! })
//! ```
//!
//! Inside a tenant scope, files go to `{TENANCY_DISK_PREFIX}/{tenant}/{CABINET_DIRECTORY}/…` on
//! `TENANCY_DISK`, so deleting the tenant deletes them. Queries use the default connection, which
//! is the tenant's database. Outside a tenant scope, cabinet uses `CABINET_DISK` as usual.

use laravel::db::Migrations;
use laravel::storage::{self, Disk};

use crate::Result;

pub(crate) struct Active {
    pub(crate) disk: Disk,
    pub(crate) disk_name: String,
    pub(crate) root: String,
}

/// The active tenant's disk and directory, inside a tenant scope.
pub(crate) fn active() -> Result<Option<Active>> {
    let Some(context) = tenancy::try_current() else {
        return Ok(None);
    };
    let tenant_disk =
        tenancy::storage::disk_of(context.id()).map_err(|error| laravel::Error::msg(error.to_string()))?;
    let disk_name = laravel::config().section::<tenancy::TenancyConfig>().disk.clone();
    Ok(Some(Active {
        disk: storage::disk(&disk_name)?,
        disk_name,
        root: tenant_disk.root().to_owned(),
    }))
}

/// The app's tenant migrations with cabinet's tables added, for
/// `TenancyServiceProvider::new(..)`.
pub fn with_migrations(mut tenant_migrations: Migrations) -> Migrations {
    tenant_migrations.add(crate::migrations());
    tenant_migrations
}
