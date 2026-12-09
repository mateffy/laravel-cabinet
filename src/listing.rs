use laravel::db::col;
use serde::Serialize;

use crate::entry::{self, EntryData, entry_data};
use crate::registry::{Fixed, registry};
use crate::tables::{FOLDERS, table};
use crate::{Error, FolderPath, Result, Rules};

/// What a folder holds, as the browser shows it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(export))]
pub struct Listing {
    /// The folder itself.
    pub folder: FolderInfo,
    /// The folders from the root to this one, the root first and this one last.
    pub breadcrumbs: Vec<Breadcrumb>,
    /// The folders inside it: fixed folders first, in their declared order, then the others by
    /// name.
    pub folders: Vec<FolderInfo>,
    /// The entries in it, in order.
    pub entries: Vec<EntryData>,
    /// What it accepts.
    pub rules: Rules,
}

/// A folder in a listing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(export))]
pub struct FolderInfo {
    /// Its path.
    #[cfg_attr(feature = "typescript", ts(type = "string"))]
    pub path: FolderPath,
    /// Its name in the path.
    pub name: String,
    /// The name to show: a fixed folder's label, or a model's label.
    pub label: String,
    /// `fixed` (declared in code), `model` (a model's folder), `structure` (on the way to fixed
    /// folders), or `dynamic` (made by a user or code).
    pub kind: String,
    /// Whether users may rename, move, and delete it.
    pub editable: bool,
}

/// A step in the path to a folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(export))]
pub struct Breadcrumb {
    /// Its path.
    #[cfg_attr(feature = "typescript", ts(type = "string"))]
    pub path: FolderPath,
    /// The name to show.
    pub label: String,
}

pub(crate) async fn list(path: &FolderPath, search: Option<&str>) -> Result<Listing> {
    let registry = registry().await?;
    let fixed = registry.fixed(path);
    let stored = crate::folder::exists(path).await?;
    let has_entries = !path.is_root()
        && table(crate::tables::ENTRIES)
            .filter(col("folder").eq(path.as_str()))
            .exists()
            .await?;
    if fixed.is_none() && !stored && !has_entries {
        return Err(Error::FolderNotFound(path.to_string()));
    }

    let mut folders: Vec<FolderInfo> = registry
        .declared_children(path)
        .await?
        .into_iter()
        .map(|child| FolderInfo {
            name: child.path.name().to_owned(),
            path: child.path,
            label: child.label,
            kind: child.fixed.kind().to_owned(),
            editable: false,
        })
        .collect();
    let mut dynamic: Vec<(String, String)> = table(FOLDERS)
        .select(["path", "name"])
        .filter(col("parent").eq(path.as_str()))
        .get()
        .await?;
    dynamic.sort_by_key(|(_, name)| name.to_lowercase());
    for (child, name) in dynamic {
        let child = FolderPath::parse(&child)?;
        if folders.iter().any(|folder| folder.path == child) {
            continue;
        }
        let label = match registry.fixed(&child) {
            Some(Fixed::Model { .. }) => registry.label(&child).await?,
            _ => name.clone(),
        };
        let kind = registry.fixed(&child).map_or("dynamic", |fixed| fixed.kind());
        folders.push(FolderInfo {
            path: child,
            name,
            label,
            kind: kind.to_owned(),
            editable: kind == "dynamic",
        });
    }

    let mut entries = entry::Entry::in_folder(path).await?;
    if let Some(search) = search.map(str::trim).filter(|search| !search.is_empty()) {
        let search = search.to_lowercase();
        entries.retain(|entry| entry.name.to_lowercase().contains(&search));
        folders.retain(|folder| folder.label.to_lowercase().contains(&search));
    }
    let mut data = Vec::with_capacity(entries.len());
    for entry in &entries {
        data.push(entry_data(&registry, entry).await?);
    }

    let mut breadcrumbs = vec![Breadcrumb {
        path: FolderPath::root(),
        label: registry.label(&FolderPath::root()).await?,
    }];
    for ancestor in path.ancestors().into_iter().rev() {
        breadcrumbs.push(Breadcrumb {
            label: registry.label(&ancestor).await?,
            path: ancestor,
        });
    }
    let label = breadcrumbs.last().map_or_else(String::new, |crumb| crumb.label.clone());

    Ok(Listing {
        folder: FolderInfo {
            path: path.clone(),
            name: path.name().to_owned(),
            label,
            kind: fixed.as_ref().map_or("dynamic", Fixed::kind).to_owned(),
            editable: fixed.is_none(),
        },
        breadcrumbs,
        folders,
        entries: data,
        rules: crate::Folder::at(path.clone()).rules().await?,
    })
}
