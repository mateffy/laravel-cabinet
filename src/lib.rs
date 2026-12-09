//! Files for [Laravel Rust](https://laravel.com/rust/docs): a folder is a path, not a row.
//!
//! Each model has a folder of its own, from its key, with fixed folders that you declare in code.
//! Users add folders anywhere inside them, also inside fixed folders. A folder holds entries: a
//! file on a disk, a link (to a web page, or to an ID like `spotify:track:…`), a video on
//! YouTube or Vimeo, or a model of your app. Image variants are a typed enum that you define once.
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
//! contact.files(ContactFolder::Images).add(upload).await?;
//! let url = entry.url(Variant::Thumb).await?;
//! ```
//!
//! Register [`CabinetServiceProvider`] in `src/app.rs` to add the tables, the commands, and the
//! HTTP API that the React components use.

#[cfg(not(any(feature = "postgres", feature = "mysql", feature = "sqlite")))]
compile_error!("enable at least one database feature of laravel-cabinet: `postgres`, `mysql`, or `sqlite`");

mod authorize;
mod config;
mod entry;
mod error;
mod file;
pub mod folder;
mod folders;
pub mod http;
mod kind;
mod listing;
mod path;
mod provider;
mod record;
mod registry;
pub mod sources;
mod tables;
pub mod transform;
mod variant;

#[cfg(feature = "tenants")]
pub mod tenants;

pub mod console;

pub use authorize::{Action, AllowAll, Authorizer, Target, TargetEntry, authorize_with};
pub use config::CabinetConfig;
pub use entry::{Entry, EntryData, EntryTarget, Preview};
pub use error::{Error, Result};
pub use file::{Added, Contents, MadeVariant, StoredFile};
pub use folder::{Collection, Folder};
pub use folders::{FolderSet, Folders, HasFolder, HasFolderExt, NoFolders, Rules};
pub use kind::Kind;
pub use listing::{Breadcrumb, FolderInfo, Listing};
pub use path::FolderPath;
pub use provider::{CabinetServiceProvider, migrations};
pub use record::Placeable;
pub use variant::{Fit, Format, NoVariants, Spec, Variants};

/// Derives [`Variants`] for an enum of image variants: `#[variant(cover(320, 320), format = Webp)]`.
pub use laravel_cabinet_macros::Variants;

/// Derives [`Folders`] for an enum of fixed folders: `#[folder("images", accepts = [Image])]`.
pub use laravel_cabinet_macros::Folders;

/// The time format of the JSON the HTTP API returns, and of `created_at` on entries.
pub(crate) type Timestamp = laravel::time::Timestamp;
