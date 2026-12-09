//! References: a model uses entries in roles, such as a listing's cover and gallery. The entries
//! stay in their home folders; a reference only points to an entry.
//!
//! ```ignore
//! #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, cabinet::References)]
//! pub enum ListingRef {
//!     #[reference("cover", one, accepts = [Image])]
//!     Cover,
//!     #[reference("gallery", accepts = [Image], max = 20)]
//!     Gallery,
//!     #[reference("contract", one, accepts = [Pdf], on_delete = Restrict)]
//!     Contract,
//! }
//!
//! impl cabinet::HasReferences for Listing {
//!     type References = ListingRef;
//! }
//!
//! listing.references(ListingRef::Cover).attach(&entry).await?;
//! listing.references(ListingRef::Gallery).sync(&ids).await?;
//! let cover = listing.references(ListingRef::Cover).first_url(Variant::Thumb).await?;
//! ```

use std::fmt::Debug;
use std::future::Future;
use std::hash::Hash;

use laravel::db::{self, col, values};
use laravel::http::Request;
use serde::{Deserialize, Serialize};

use crate::authorize::{Action, allow};
use crate::events::{self, Referenced, Referencing, Unreferenced};
use crate::registry::{Registry, registry};
use crate::sources::Source;
use crate::tables::{REFERENCES, now, table, timestamp};
use crate::{Entry, Error, Kind, Placeable, Result, Rules, Timestamp, Variants};

/// The roles of a model: a fieldless enum, usually derived with
/// [`#[derive(cabinet::References)]`](derive@crate::References).
pub trait References: Copy + Eq + Hash + Debug + Send + Sync + 'static {
    /// Every role.
    fn all() -> &'static [Self];

    /// The role's name in the database, such as `cover`.
    fn name(self) -> &'static str;

    /// What the role holds.
    fn role(self) -> Role;
}

/// What a role holds: one entry or a list, which kinds, sources, and sizes, and what happens
/// when an entry is deleted.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Role {
    /// Whether the role holds one entry. Attaching replaces it.
    pub one: bool,
    /// The kinds, sources, and the largest file it accepts.
    pub rules: Rules,
    /// The most entries, for a list.
    pub max: Option<usize>,
    /// What deleting an entry does.
    pub on_delete: OnDelete,
}

/// What deleting an entry does to a reference to it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OnDelete {
    /// The reference goes with the entry.
    #[default]
    Detach,
    /// The entry can't be deleted while the reference exists.
    Restrict,
}

impl Role {
    /// A role that holds an ordered list of entries.
    pub fn many() -> Self {
        Self::default()
    }

    /// A role that holds one entry.
    pub fn one() -> Self {
        Self {
            one: true,
            ..Self::default()
        }
    }

    /// Accepts only these kinds.
    #[must_use]
    pub fn accepts(mut self, kinds: impl IntoIterator<Item = Kind>) -> Self {
        self.rules = self.rules.accepts(kinds);
        self
    }

    /// Accepts entries of the source `S` too. Without any, every source is accepted.
    #[must_use]
    pub fn source<S: Source>(mut self) -> Self {
        self.rules = self.rules.source::<S>();
        self
    }

    /// Accepts entries of the source named `name` too.
    #[must_use]
    pub fn source_name(mut self, name: &str) -> Self {
        self.rules = self.rules.source_name(name);
        self
    }

    /// Accepts files of up to `megabytes`.
    #[must_use]
    pub fn max_megabytes(mut self, megabytes: u64) -> Self {
        self.rules = self.rules.max_megabytes(megabytes);
        self
    }

    /// Holds `max` entries at most.
    #[must_use]
    pub fn max(mut self, max: usize) -> Self {
        self.max = Some(max);
        self
    }

    /// What deleting an entry does.
    #[must_use]
    pub fn on_delete(mut self, on_delete: OnDelete) -> Self {
        self.on_delete = on_delete;
        self
    }

    /// The most entries the role holds.
    fn limit(&self) -> Option<usize> {
        if self.one { Some(1) } else { self.max }
    }
}

/// A model with roles. Its identity is its [`Placeable`] type and key. Register it with
/// [`CabinetServiceProvider::references`](crate::CabinetServiceProvider::references).
pub trait HasReferences: Placeable {
    /// The roles, an enum that derives [`References`].
    type References: References;
}

/// The references of a model that implements [`HasReferences`].
pub trait HasReferencesExt: HasReferences {
    /// The entries that this model uses in `role`.
    fn references(&self, role: Self::References) -> ReferenceSet {
        ReferenceSet {
            model_type: Self::TYPE,
            model_key: self.record_key(),
            role: role.name(),
            rules: role.role(),
        }
    }

    /// Removes every reference of this model, such as when it is deleted. `cabinet:clean` removes
    /// the references of models that no longer exist.
    fn references_clear(&self) -> impl Future<Output = Result<()>> + Send {
        let key = self.record_key();
        async move { clear(Self::TYPE, &key).await }
    }
}

impl<T: HasReferences> HasReferencesExt for T {}

/// A use of an entry by a model, in a role, at a position.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reference {
    /// Its ID.
    pub id: String,
    /// The entry it points to.
    pub entry_id: String,
    /// The model's type, such as `listing`.
    pub model_type: String,
    /// The model's key.
    pub model_key: String,
    /// The role, such as `cover`.
    pub role: String,
    /// Its place in the role's order.
    pub position: i64,
    /// When it was made.
    pub created_at: Timestamp,
}

#[derive(db::FromRow)]
struct ReferenceRow {
    id: String,
    entry_id: String,
    model_type: String,
    model_key: String,
    role: String,
    position: i64,
    created_at: i64,
}

const COLUMNS: [&str; 7] = [
    "id",
    "entry_id",
    "model_type",
    "model_key",
    "role",
    "position",
    "created_at",
];

impl From<ReferenceRow> for Reference {
    fn from(row: ReferenceRow) -> Self {
        Self {
            id: row.id,
            entry_id: row.entry_id,
            model_type: row.model_type,
            model_key: row.model_key,
            role: row.role,
            position: row.position,
            created_at: timestamp(row.created_at),
        }
    }
}

async fn query(condition: db::Condition) -> Result<Vec<Reference>> {
    let rows: Vec<ReferenceRow> = table(REFERENCES)
        .select(COLUMNS)
        .filter(condition)
        .order_by("model_type")
        .order_by("model_key")
        .order_by("role")
        .order_by("position")
        .get()
        .await?;
    Ok(rows.into_iter().map(Reference::from).collect())
}

/// The entries of one role of one model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReferenceSet {
    model_type: &'static str,
    model_key: String,
    role: &'static str,
    rules: Role,
}

impl ReferenceSet {
    fn of_model(&self) -> db::Condition {
        col("model_type").eq(self.model_type) & col("model_key").eq(self.model_key.as_str()) & col("role").eq(self.role)
    }

    /// The references, in order.
    pub async fn all(&self) -> Result<Vec<Reference>> {
        query(self.of_model()).await
    }

    /// The IDs of the entries, in order, such as for a `FileInput`.
    pub async fn ids(&self) -> Result<Vec<String>> {
        Ok(self
            .all()
            .await?
            .into_iter()
            .map(|reference| reference.entry_id)
            .collect())
    }

    /// The entries, in order.
    pub async fn entries(&self) -> Result<Vec<Entry>> {
        Entry::find_existing(&self.ids().await?).await
    }

    /// The first entry, such as the one of a `one` role.
    pub async fn first(&self) -> Result<Option<Entry>> {
        Ok(self.entries().await?.into_iter().next())
    }

    /// The URL of `variant` of the first entry's image.
    pub async fn first_url<V: Variants>(&self, variant: V) -> Result<Option<String>> {
        match self.first().await? {
            Some(entry) => entry.url(variant).await,
            None => Ok(None),
        }
    }

    /// Adds `entry` to the role: at the end of a list, or in place of the entry of a `one` role.
    /// An entry that is in the role already stays where it is.
    pub async fn attach(&self, entry: &Entry) -> Result<()> {
        let registry = registry().await?;
        let current = self.all().await?;
        if current.iter().any(|reference| reference.entry_id == entry.id) {
            return Ok(());
        }
        let mut ids: Vec<String> = if self.rules.one {
            Vec::new()
        } else {
            current.iter().map(|reference| reference.entry_id.clone()).collect()
        };
        ids.push(entry.id.clone());
        self.apply(&registry, &current, &ids, std::slice::from_ref(entry)).await
    }

    /// Makes the role hold exactly the entries `ids`, in this order.
    pub async fn sync(&self, ids: &[impl AsRef<str>]) -> Result<()> {
        let mut unique: Vec<String> = Vec::new();
        for id in ids {
            if !unique.iter().any(|known| known == id.as_ref()) {
                unique.push(id.as_ref().to_owned());
            }
        }
        let registry = registry().await?;
        let current = self.all().await?;
        let entries = Entry::find_many(&unique).await?;
        self.apply(&registry, &current, &unique, &entries).await
    }

    /// Like [`attach`](Self::attach), for an entry that a request names: the request must be
    /// allowed to view the entry's home folder.
    pub async fn attach_for(&self, request: &Request, entry: &Entry) -> laravel::Result<()> {
        allow(request, Action::View, &entry.folder, Some(entry)).await?;
        self.attach(entry).await.map_err(Error::into_laravel)
    }

    /// Like [`sync`](Self::sync), for entry IDs that a request sends, such as a `FileInput`'s
    /// value: the request must be allowed to view each entry's home folder.
    pub async fn sync_for(&self, request: &Request, ids: &[impl AsRef<str>]) -> laravel::Result<()> {
        let ids: Vec<String> = ids.iter().map(|id| id.as_ref().to_owned()).collect();
        for entry in Entry::find_many(&ids).await.map_err(Error::into_laravel)? {
            allow(request, Action::View, &entry.folder, Some(&entry)).await?;
        }
        self.sync(&ids).await.map_err(Error::into_laravel)
    }

    /// Removes `entry` from the role.
    pub async fn detach(&self, entry: &Entry) -> Result<()> {
        let removed = query(self.of_model() & col("entry_id").eq(entry.id.as_str())).await?;
        table(REFERENCES)
            .filter(self.of_model() & col("entry_id").eq(entry.id.as_str()))
            .delete()
            .await?;
        for reference in removed {
            events::dispatch(Unreferenced { reference }).await;
        }
        Ok(())
    }

    /// Checks the rules, runs the hooks, and stores `ids` as the role's entries. `entries` are the
    /// entries that are new in the role, or all of them.
    async fn apply(&self, registry: &Registry, current: &[Reference], ids: &[String], entries: &[Entry]) -> Result<()> {
        if let Some(limit) = self.rules.limit()
            && ids.len() > limit
        {
            return Err(Error::Rejected(if self.rules.one {
                format!("the role {} holds one entry", self.role)
            } else {
                format!("the role {} holds at most {limit} entries", self.role)
            }));
        }
        let added: Vec<&Entry> = entries
            .iter()
            .filter(|entry| !current.iter().any(|reference| reference.entry_id == entry.id))
            .collect();
        for entry in &added {
            self.rules
                .rules
                .allows(entry.kind, &entry.source, entry.size())
                .map_err(Error::Rejected)?;
        }
        for entry in &added {
            registry
                .hooks
                .referencing(&Referencing {
                    entry: (*entry).clone(),
                    model_type: self.model_type.to_owned(),
                    model_key: self.model_key.clone(),
                    role: self.role.to_owned(),
                })
                .await?;
        }
        let removed: Vec<Reference> = current
            .iter()
            .filter(|reference| !ids.contains(&reference.entry_id))
            .cloned()
            .collect();
        let now = now();
        let stored = crate::tables::transaction(async || {
            if !removed.is_empty() {
                let gone: Vec<&str> = removed.iter().map(|reference| reference.id.as_str()).collect();
                table(REFERENCES).filter(col("id").is_in(&gone)).delete().await?;
            }
            let mut stored = Vec::new();
            for (position, id) in ids.iter().enumerate() {
                let position = i64::try_from(position).unwrap_or(i64::MAX);
                match current.iter().find(|reference| &reference.entry_id == id) {
                    Some(reference) if reference.position == position => {}
                    Some(reference) => {
                        table(REFERENCES)
                            .filter(col("id").eq(reference.id.as_str()))
                            .update(values! { position: position, updated_at: now })
                            .await?;
                    }
                    None => {
                        let reference = Reference {
                            id: crate::tables::new_id(),
                            entry_id: id.clone(),
                            model_type: self.model_type.to_owned(),
                            model_key: self.model_key.clone(),
                            role: self.role.to_owned(),
                            position,
                            created_at: timestamp(now),
                        };
                        table(REFERENCES)
                            .insert(values! {
                                id: &reference.id,
                                entry_id: &reference.entry_id,
                                model_type: &reference.model_type,
                                model_key: &reference.model_key,
                                role: &reference.role,
                                position: position,
                                created_at: now,
                                updated_at: now,
                            })
                            .await?;
                        stored.push(reference);
                    }
                }
            }
            Ok(stored)
        })
        .await?;
        for reference in removed {
            events::dispatch(Unreferenced { reference }).await;
        }
        for reference in stored {
            events::dispatch(Referenced { reference }).await;
        }
        Ok(())
    }
}

/// A reference as the HTTP API returns it, with the model's title and URL.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(export))]
pub struct ReferenceData {
    /// The model's type, such as `listing`.
    pub model_type: String,
    /// The model's key.
    pub model_key: String,
    /// The role, such as `cover`.
    pub role: String,
    /// Its place in the role's order.
    pub position: i64,
    /// The model's title, when its type is registered and it exists.
    pub title: Option<String>,
    /// The model's page.
    pub url: Option<String>,
}

impl Reference {
    /// The reference as the HTTP API returns it.
    pub async fn data(&self) -> Result<ReferenceData> {
        let registry = registry().await?;
        let record = registry.record(&self.model_type, &self.model_key).await?;
        Ok(ReferenceData {
            model_type: self.model_type.clone(),
            model_key: self.model_key.clone(),
            role: self.role.clone(),
            position: self.position,
            title: record.as_ref().map(|record| record.title.clone()),
            url: record.and_then(|record| record.url),
        })
    }
}

/// The references to the entry `id`.
pub(crate) async fn of_entry(id: &str) -> Result<Vec<Reference>> {
    query(col("entry_id").eq(id)).await
}

pub(crate) async fn delete_of_entry(id: &str) -> Result<()> {
    table(REFERENCES).filter(col("entry_id").eq(id)).delete().await?;
    Ok(())
}

/// Refuses to delete `entries` when a model that exists uses one of them in a role that restricts
/// deletion.
pub(crate) async fn check_restrict(registry: &Registry, entries: &[Entry]) -> Result<()> {
    if entries.is_empty() {
        return Ok(());
    }
    let ids: Vec<&str> = entries.iter().map(|entry| entry.id.as_str()).collect();
    for reference in query(col("entry_id").is_in(&ids)).await? {
        let restricts = registry
            .role(&reference.model_type, &reference.role)
            .is_some_and(|role| role.on_delete == OnDelete::Restrict);
        if !restricts {
            continue;
        }
        if let Some(record) = registry.record(&reference.model_type, &reference.model_key).await? {
            return Err(Error::Conflict(format!(
                "this entry is used by {} as {}",
                record.title, reference.role
            )));
        }
    }
    Ok(())
}

/// Removes every reference of a model.
pub(crate) async fn clear(model_type: &str, model_key: &str) -> Result<()> {
    let condition = || col("model_type").eq(model_type) & col("model_key").eq(model_key);
    let removed = query(condition()).await?;
    table(REFERENCES).filter(condition()).delete().await?;
    for reference in removed {
        events::dispatch(Unreferenced { reference }).await;
    }
    Ok(())
}

/// Removes the references of registered models that no longer exist. Returns how many.
pub(crate) async fn clean(dry_run: bool) -> Result<Vec<(String, String)>> {
    let registry = registry().await?;
    let models: Vec<(String, String)> = table(REFERENCES)
        .select(["model_type", "model_key"])
        .distinct()
        .get()
        .await?;
    let mut gone = Vec::new();
    for (model_type, model_key) in models {
        if registry.record_type(&model_type).is_none() {
            continue;
        }
        if registry.record(&model_type, &model_key).await?.is_none() {
            if !dry_run {
                clear(&model_type, &model_key).await?;
            }
            gone.push((model_type, model_key));
        }
    }
    Ok(gone)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_role_takes_its_builders() {
        let role = Role::one()
            .accepts([Kind::Image])
            .source::<crate::sources::Disk>()
            .source_name("youtube")
            .max_megabytes(2)
            .max(5)
            .on_delete(OnDelete::Restrict);
        assert!(role.one);
        assert_eq!(role.max, Some(5));
        assert_eq!(role.rules.accepts, [Kind::Image]);
        assert!(role.rules.sources.contains(&"disk".to_owned()));
        assert!(role.rules.sources.contains(&"youtube".to_owned()));
        assert_eq!(role.rules.max_bytes, Some(2 * 1024 * 1024));
        assert_eq!(role.on_delete, OnDelete::Restrict);
        assert_eq!(role.limit(), Some(1));
        assert_eq!(Role::many().max(5).limit(), Some(5));
        assert_eq!(Role::many().limit(), None);
    }
}
