use laravel::db::col;
use laravel::time::ToSpan as _;
use serde::Serialize;

use crate::actions::ActionInfo;
use crate::connection::Connection;
use crate::connectors::{Connect, Identity, RemoteItem, RemoteItemData, RemotePage};
use crate::entry::{self, EntryData, entry_data};
use crate::registry::{Fixed, Registry, registry};
use crate::tables::{ENTRIES, FOLDERS, table};
use crate::{Error, FolderPath, Result, Rules};

/// How long a page of a mount is cached, in seconds.
const LISTING_SECONDS: i64 = 60;
/// How long the folder IDs of a mount's paths are cached, in seconds.
const FOLDER_ID_SECONDS: i64 = 86_400;
/// How many pages of a remote folder are read to find the ID of one child folder.
const ID_PAGES: usize = 10;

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
    /// The files of a mount. Empty outside mounts.
    pub remote: Vec<RemoteItemData>,
    /// The position of the next page, or `null` for the last page.
    pub cursor: Option<String>,
    /// The server actions that show in this folder.
    pub actions: Vec<ActionInfo>,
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
    /// folders), `dynamic` (a user folder), `mount` (a connection's folder), or `feed`.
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

/// The folder at `path` as a listing shows it.
pub(crate) async fn folder_info(registry: &Registry, path: &FolderPath) -> Result<FolderInfo> {
    let fixed = registry.fixed(path);
    Ok(FolderInfo {
        path: path.clone(),
        name: path.name().to_owned(),
        label: registry.label(path).await?,
        kind: fixed.as_ref().map_or("dynamic", Fixed::kind).to_owned(),
        editable: fixed.is_none(),
    })
}

pub(crate) async fn list(path: &FolderPath, search: Option<&str>, cursor: Option<&str>) -> Result<Listing> {
    let registry = registry().await?;
    let connection = Connection::of_mount(path).await?;
    let mount = connection.as_ref().map(|connection| &connection.mount);
    let inside_mount = connection.is_some();
    let fixed = registry.fixed(path);
    let stored = crate::folder::exists(path).await?;
    let has_entries = !path.is_root() && table(ENTRIES).filter(col("folder").eq(path.as_str())).exists().await?;
    let above_mount = Connection::all().await?.iter().any(|known| known.mount.is_within(path));
    if fixed.is_none() && !stored && !has_entries && !inside_mount && !above_mount {
        return Err(Error::FolderNotFound(path.to_string()));
    }

    let mut folders = declared_folders(&registry, path).await?;
    folders.extend(stored_folders(&registry, path).await?);
    folders.extend(mount_folders(path).await?);
    if let Some(connection) = &connection
        && mount == Some(path)
        && let Ok(connector) = registry.connector(&connection.connector)
    {
        for feed in connector.feeds() {
            folders.push(FolderInfo {
                path: path.child(format!("@{feed}")),
                name: format!("@{feed}"),
                label: crate::registry::title_case(feed),
                kind: "feed".to_owned(),
                editable: false,
            });
        }
    }

    let mut entries = entry::Entry::in_folder(path).await?;
    let search = search.map(str::trim).filter(|search| !search.is_empty());
    let mut remote = match &connection {
        Some(connection) if inside_mount => remote_page(&registry, connection, path, search, cursor).await?,
        _ => RemotePage::default(),
    };
    if let Some(search) = search {
        let search = search.to_lowercase();
        entries.retain(|entry| entry.name.to_lowercase().contains(&search));
        folders.retain(|folder| folder.label.to_lowercase().contains(&search));
    }
    let mut data = Vec::with_capacity(entries.len());
    for entry in &entries {
        data.push(entry_data(&registry, entry).await?);
    }

    for item in remote.items.iter().filter(|item| item.folder) {
        folders.push(FolderInfo {
            path: path.child(&item.name),
            name: item.name.clone(),
            label: item.name.clone(),
            kind: "mount".to_owned(),
            editable: false,
        });
    }
    let cursor = remote.cursor.clone();
    let files: Vec<RemoteItem> = remote.items.drain(..).filter(|item| !item.folder).collect();
    let remote = remote_data(connection.as_ref(), &registry, files).await?;

    Ok(Listing {
        folder: info_of(
            path,
            &registry,
            connection.as_ref(),
            fixed.as_ref().map_or("dynamic", Fixed::kind),
            fixed.is_none() && connection.is_none(),
        )
        .await?,
        breadcrumbs: breadcrumbs(path, &registry, connection.as_ref()).await?,
        folders,
        entries: data,
        remote,
        cursor,
        actions: registry
            .actions
            .iter()
            .filter(|action| action.shows_in(path))
            .map(|action| action.info.clone())
            .collect(),
        rules: match &connection {
            Some(connection) => connection.rules_at(path).await?,
            None => crate::Folder::at(path.clone()).rules_with(&registry).await?,
        },
    })
}

/// The folders that code declares in `path`.
async fn declared_folders(registry: &Registry, path: &FolderPath) -> Result<Vec<FolderInfo>> {
    Ok(registry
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
        .collect())
}

/// The user folders inside `path`.
async fn stored_folders(registry: &Registry, path: &FolderPath) -> Result<Vec<FolderInfo>> {
    let mut user_folders: Vec<(String, String)> = table(FOLDERS)
        .select(["path", "name"])
        .filter(col("parent").eq(path.as_str()))
        .get()
        .await?;
    user_folders.sort_by_key(|(_, name)| name.to_lowercase());
    let mut folders = Vec::new();
    for (child, name) in user_folders {
        let child = FolderPath::parse(&child)?;
        if folders.iter().any(|folder: &FolderInfo| folder.path == child) {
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
    Ok(folders)
}

/// The mounts that are inside `path`.
async fn mount_folders(path: &FolderPath) -> Result<Vec<FolderInfo>> {
    Ok(Connection::mounts_in(path)
        .await?
        .into_iter()
        .map(|connection| FolderInfo {
            path: connection.mount.clone(),
            name: connection.mount.name().to_owned(),
            label: connection.name.clone(),
            kind: "mount".to_owned(),
            editable: false,
        })
        .collect())
}

/// The label of the folder itself, and its kind.
async fn info_of(
    path: &FolderPath,
    registry: &Registry,
    connection: Option<&Connection>,
    kind: &str,
    editable: bool,
) -> Result<FolderInfo> {
    let (label, kind) = match connection {
        Some(connection) if path == &connection.mount => (connection.name.clone(), "mount"),
        Some(_) if feed_of(path).is_some() => {
            (crate::registry::title_case(path.name().trim_start_matches('@')), "feed")
        }
        Some(_) => (path.name().to_owned(), "mount"),
        None => (registry.label(path).await?, kind),
    };
    Ok(FolderInfo {
        path: path.clone(),
        name: path.name().to_owned(),
        label,
        kind: kind.to_owned(),
        editable,
    })
}

/// The path from the root to `path`, with the mount's name where a connection starts.
async fn breadcrumbs(
    path: &FolderPath,
    registry: &Registry,
    connection: Option<&Connection>,
) -> Result<Vec<Breadcrumb>> {
    let mount = connection.as_ref().map(|connection| connection.mount.clone());
    let mut breadcrumbs = vec![Breadcrumb {
        path: FolderPath::root(),
        label: registry.label(&FolderPath::root()).await?,
    }];
    for ancestor in path.ancestors().into_iter().rev() {
        let label = if mount.as_ref() == Some(&ancestor) {
            connection
                .as_ref()
                .map_or_else(|| ancestor.name().to_owned(), |connection| connection.name.clone())
        } else if mount
            .as_ref()
            .is_some_and(|mount| ancestor != *mount && ancestor.is_within(mount))
        {
            ancestor.name().to_owned()
        } else {
            registry.label(&ancestor).await?
        };
        breadcrumbs.push(Breadcrumb { path: ancestor, label });
    }
    Ok(breadcrumbs)
}

/// The feed of a path inside a mount, such as `recent`.
fn feed_of(path: &FolderPath) -> Option<&str> {
    let name = path.name();
    name.strip_prefix('@')
}

/// One page of a mount: the connector's list, a feed, or a search.
async fn remote_page(
    registry: &Registry,
    connection: &Connection,
    path: &FolderPath,
    search: Option<&str>,
    cursor: Option<&str>,
) -> Result<RemotePage> {
    let connector = registry.connector(&connection.connector)?;
    let connect = Connect::of(connection);
    let at_mount = path == &connection.mount;
    let feed = feed_of(path);
    if let Some(feed) = feed {
        return Ok(connector.feed(&connect, feed, cursor).await?.unwrap_or_default());
    }
    let folder = folder_argument(connection, registry, path).await?;
    if at_mount && cursor.is_none() && search.is_none() {
        let key = format!("cabinet:connections:{}:list:{}", connection.id, path);
        return laravel::cache::remember(&key, LISTING_SECONDS.seconds(), || async {
            connector
                .list(&connect, folder.as_deref(), None)
                .await
                .map_err(Error::into_laravel)
        })
        .await
        .map_err(Error::from);
    }
    if at_mount
        && connector.capabilities().search
        && let Some(search) = search
    {
        return Ok(connector.search(&connect, search, cursor).await?.unwrap_or_default());
    }
    let mut page = connector.list(&connect, folder.as_deref(), cursor).await?;
    if let Some(search) = search {
        let search = search.to_lowercase();
        page.items.retain(|item| item.name.to_lowercase().contains(&search));
    }
    Ok(page)
}

/// What a connector's `list` gets for `path`: the path inside the root, or the remote folder ID.
async fn folder_argument(connection: &Connection, registry: &Registry, path: &FolderPath) -> Result<Option<String>> {
    if path == &connection.mount {
        return Ok(None);
    }
    let Some(rest) = path.as_str().strip_prefix(&format!("{}/", connection.mount)) else {
        return Ok(None);
    };
    let connector = registry.connector(&connection.connector)?;
    if connector.identity() == Identity::Path {
        return Ok(Some(rest.to_owned()));
    }
    let key = |path: &FolderPath| format!("cabinet:connections:{}:folder:{path}", connection.id);
    if let Ok(Some(id)) = laravel::cache::get::<String>(&key(path)).await {
        return Ok(Some(id));
    }
    // The cache lost the IDs: list from the mount root again, one level at a time.
    let connect = Connect::of(connection);
    let mut parent: Option<String> = None;
    let mut built = connection.mount.clone();
    for segment in rest.split('/') {
        built = built.child(segment);
        let id = find_child(&**connector, &connect, parent.as_deref(), segment, &built).await?;
        if let Err(error) = laravel::cache::put(&key(&built), &id, FOLDER_ID_SECONDS.seconds()).await {
            tracing::debug!(%error, "cabinet: couldn't cache a remote folder ID");
        }
        parent = Some(id);
    }
    Ok(parent)
}

/// The ID of the remote folder named `segment`, read from its parent.
async fn find_child(
    connector: &dyn crate::connectors::DynConnector,
    connect: &Connect,
    parent: Option<&str>,
    segment: &str,
    path: &FolderPath,
) -> Result<String> {
    let mut cursor: Option<String> = None;
    for _ in 0..ID_PAGES {
        let page = connector.list(connect, parent, cursor.as_deref()).await?;
        if let Some(found) = page.items.iter().find(|item| item.folder && item.name == segment) {
            return Ok(found.id.clone());
        }
        cursor = page.cursor;
        if cursor.is_none() {
            break;
        }
    }
    Err(Error::FolderNotFound(path.to_string()))
}

/// The remote files of a page, with the entry that each one has, and a thumbnail URL when the
/// connector has thumbnails.
async fn remote_data(
    connection: Option<&Connection>,
    registry: &Registry,
    items: Vec<RemoteItem>,
) -> Result<Vec<RemoteItemData>> {
    let Some(connection) = connection else {
        return Ok(Vec::new());
    };
    let thumbnails = registry
        .connector(&connection.connector)
        .is_ok_and(|connector| connector.capabilities().thumbnails);
    let ids: Vec<String> = items.iter().map(|item| item.id.clone()).collect();
    let entries = if ids.is_empty() {
        Vec::new()
    } else {
        entry::query(col("connection_id").eq(connection.id.as_str()) & col("external_id").is_in(&ids)).await?
    };
    Ok(items
        .into_iter()
        .map(|item| {
            let entry = entries
                .iter()
                .find(|entry| entry.external_id.as_deref() == Some(item.id.as_str()));
            let entry_id = entry
                .filter(|entry| entry.folder.is_within(&connection.mount) || entry.folder == connection.mount)
                .map(|entry| entry.id.clone());
            let thumbnail_url = thumbnails.then(|| crate::remote::thumbnail_url(connection, &item.id));
            RemoteItemData {
                item,
                connection: connection.id.clone(),
                thumbnail_url,
                entry_id,
            }
        })
        .collect())
}
