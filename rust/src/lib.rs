//! Files and folders for [Laravel Rust](https://laravel.com/rust/docs) apps.
//!
//! Each model has a folder of its own, from its key, with fixed folders that you declare in code.
//! Users add folders anywhere inside them, also inside fixed folders. A folder holds entries: a
//! file on a disk, a link (to a web page, or to an ID like `spotify:track:…`), a video on
//! YouTube or Vimeo, or a model of your app. Each entry has one home folder and owns its bytes.
//! Models use entries in roles, such as a cover image, with references. Image variants are a typed
//! enum that you define once.
//!
//! ```ignore
//! #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, cabinet::Variants)]
//! pub enum Variant {
//!     #[variant(cover(320, 320), format = Webp)]
//!     Thumb,
//! }
//!
//! #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, cabinet::Folders)]
//! pub enum ContactFolder {
//!     #[folder("images", accepts = [Image], variants = [Variant::Thumb])]
//!     Images,
//! }
//!
//! impl cabinet::HasFolder for Contact {
//!     type Folders = ContactFolder;
//!     const BASE: &'static str = "contacts";
//!     fn folder_key(&self) -> String { self.id.to_string() }
//!     async fn find_for_folder(key: &str) -> laravel::Result<Option<Self>> {
//!         Contact::find(key.parse::<i64>()?).await
//!     }
//! }
//!
//! let entry = contact.files(ContactFolder::Images).add_upload(&upload).await?;
//! let url = entry.url(Variant::Thumb).await?;
//! ```
//!
//! Register [`CabinetServiceProvider`] in `src/app.rs` to add the tables, the commands, and the
//! HTTP API that the React components use.

#[cfg(not(any(feature = "postgres", feature = "mysql", feature = "sqlite")))]
compile_error!("enable at least one database feature of laravel-cabinet: `postgres`, `mysql`, or `sqlite`");

pub mod actions;
mod authorize;
mod config;
mod connection;
pub mod connectors;
mod credentials;
mod entry;
mod error;
pub mod events;
mod file;
pub mod folder;
mod folders;
pub mod http;
mod kind;
mod listing;
mod path;
mod provider;
mod record;
pub mod references;
mod registry;
pub mod remote;
pub mod sources;
pub mod sync;
pub mod tables;
pub mod transform;
mod variant;

#[cfg(feature = "tenants")]
pub mod tenants;

pub mod console;

#[cfg(test)]
mod conformance;

pub use authorize::{Action, AllowAll, Authorizer, Target, TargetEntry, authorize_request, authorize_with};
pub use config::CabinetConfig;
pub use connection::{
    Connection, ConnectionData, ConnectionState, NewConnection, OnChange, OnRemoteDelete, SyncPolicy,
};
pub use connectors::{
    Capabilities, Changes, Connect, Connector, ConnectorField, ConnectorInfo, Dropbox, FieldType, Google, Graph,
    Identity, RemoteItem, RemoteItemData, RemotePage,
};
#[cfg(feature = "filesystem")]
pub use connectors::{Ftp, S3, Sftp, Webdav};
pub use entry::{Entry, EntryData, Preview, RecordRef, Remote, SyncData};
pub use error::{Error, Result, reject};
pub use file::{Added, Contents, LayoutEntry, MadeVariant, StoredFile};
pub use folder::{Collection, Folder};
pub use folders::{Candidate, FolderSet, Folders, HasFolder, HasFolderExt, NoFolders, Rules, Validator};
pub use kind::Kind;
pub use listing::{Breadcrumb, FolderInfo, Listing};
pub use path::FolderPath;
pub use provider::{CabinetServiceProvider, migrations};
pub use record::Placeable;
pub use references::{
    HasReferences, HasReferencesExt, OnDelete, Reference, ReferenceData, ReferenceSet, References, Role,
};
pub use remote::{SyncRemoteEntry, max_remote_bytes};
pub use sync::{MAX_ATTEMPTS, SyncConnection, SyncSummary};
pub use variant::{Fit, Format, NoVariants, Spec, Variants};

/// Derives [`Variants`] for an enum of image variants: `#[variant(cover(320, 320), format = Webp)]`.
pub use laravel_cabinet_macros::Variants;

/// Derives [`Folders`] for an enum of fixed folders: `#[folder("images", accepts = [Image])]`.
pub use laravel_cabinet_macros::Folders;

/// Derives [`References`] for an enum of roles:
/// `#[reference("cover", one, accepts = [Image])]`.
pub use laravel_cabinet_macros::References;

/// The time format of entries and references.
pub(crate) type Timestamp = laravel::time::Timestamp;

/// Helpers for the crate's own tests.
#[cfg(test)]
pub(crate) mod test_support {
    /// Runs `callback` in a fresh application with cabinet's tables and no HTTP routes.
    pub(crate) fn in_app<T>(callback: impl AsyncFnOnce() -> T) -> T {
        in_app_with([], callback)
    }

    /// As [`in_app`], with extra environment variables.
    pub(crate) fn in_app_with<T>(
        envs: impl IntoIterator<Item = (&'static str, &'static str)>,
        callback: impl AsyncFnOnce() -> T,
    ) -> T {
        laravel::testing::__run(app(envs).scope(callback))
    }

    /// An application with the crate's migrations run, for the tests that need a database.
    fn app(envs: impl IntoIterator<Item = (&'static str, &'static str)>) -> laravel::Application {
        laravel::Application::configure()
            .for_testing(env!("CARGO_MANIFEST_DIR"))
            .with_env("DATABASE_URL", "sqlite::memory:")
            .with_env("CABINET_ROUTES", "false")
            .with_envs(envs)
            .with_providers(|providers| {
                providers.add(crate::CabinetServiceProvider::new());
            })
            .refresh_database()
            .create()
    }
}
