//! The `dropbox` connector: Dropbox accounts.
//!
//! Identity is `id:…`, versions are `rev`s, changes come from `list_folder/continue`, and
//! thumbnails come from `get_thumbnail_v2`.

use futures::future::BoxFuture;
use serde_json::{Value, json};

use super::http::{send_bytes, send_json, send_json_missing};
use super::oauth::{DropboxOAuth, OAuth, access_token};
use super::{Capabilities, Changes, Connect, Connector, RemoteItem, RemotePage};
use crate::{Kind, Result};

/// The base of the metadata API.
const API: &str = "https://api.dropboxapi.com/2";
/// The base of the content API.
const CONTENT: &str = "https://content.dropboxapi.com/2";

/// Dropbox.
#[derive(Debug, Clone, Copy, Default)]
pub struct Dropbox;

impl Dropbox {
    /// The connector.
    pub fn new() -> Self {
        Self
    }
}

fn oauth() -> &'static dyn OAuth {
    &DropboxOAuth
}

impl Connector for Dropbox {
    const NAME: &'static str = "dropbox";
    const LABEL: &'static str = "Dropbox";

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            thumbnails: true,
            changes: true,
            feeds: false,
            search: false,
            oauth: true,
        }
    }

    fn oauth(&self) -> Option<&dyn OAuth> {
        Some(oauth())
    }

    fn list<'a>(
        &'a self,
        connect: &'a Connect,
        folder: Option<&'a str>,
        cursor: Option<&'a str>,
    ) -> BoxFuture<'a, Result<RemotePage>> {
        Box::pin(async move {
            let token = access_token(connect, oauth()).await?;
            let (url, body) = match cursor {
                Some(cursor) => (format!("{API}/files/list_folder/continue"), json!({ "cursor": cursor })),
                None => (
                    format!("{API}/files/list_folder"),
                    json!({ "path": folder.unwrap_or_default(), "recursive": false, "include_deleted": true, "limit": 200 }),
                ),
            };
            let body = send_json(laravel::http::client::post(url).token(token).json(body).accept_json()).await?;
            remember_paths(connect, &body).await;
            Ok(page(&body))
        })
    }

    fn stat<'a>(&'a self, connect: &'a Connect, id: &'a str) -> BoxFuture<'a, Result<Option<RemoteItem>>> {
        Box::pin(async move {
            let token = access_token(connect, oauth()).await?;
            let body = send_json_missing(
                laravel::http::client::post(format!("{API}/files/get_metadata"))
                    .token(token)
                    .json(json!({ "path": id }))
                    .accept_json(),
                &[409],
            )
            .await?;
            Ok(body.as_ref().and_then(item_of))
        })
    }

    fn read<'a>(&'a self, connect: &'a Connect, id: &'a str) -> BoxFuture<'a, Result<Vec<u8>>> {
        Box::pin(async move {
            let token = access_token(connect, oauth()).await?;
            let argument = serde_json::to_string(&json!({ "path": id }))?;
            send_bytes(
                laravel::http::client::post(format!("{CONTENT}/files/download"))
                    .token(token)
                    .header("dropbox-api-arg", argument),
            )
            .await
        })
    }

    fn thumbnail<'a>(
        &'a self,
        connect: &'a Connect,
        id: &'a str,
        size: Option<u32>,
    ) -> BoxFuture<'a, Result<Option<Vec<u8>>>> {
        Box::pin(async move {
            let token = access_token(connect, oauth()).await?;
            let size = size.unwrap_or(128);
            let size = match () {
                () if size <= 32 => "w32h32",
                () if size <= 64 => "w64h64",
                () if size <= 128 => "w128h128",
                () if size <= 256 => "w256h256",
                () if size <= 480 => "w480h320",
                () if size <= 640 => "w640h480",
                () if size <= 960 => "w960h640",
                () => "w1024h768",
            };
            let argument = serde_json::to_string(&json!({
                "resource": { ".tag": "path", "path": id },
                "format": { ".tag": "jpeg" },
                "size": { ".tag": size },
            }))?;
            Ok(Some(
                send_bytes(
                    laravel::http::client::post(format!("{CONTENT}/files/get_thumbnail_v2"))
                        .token(token)
                        .header("dropbox-api-arg", argument),
                )
                .await?,
            ))
        })
    }

    fn changes<'a>(&'a self, connect: &'a Connect, cursor: Option<&'a str>) -> BoxFuture<'a, Result<Option<Changes>>> {
        Box::pin(async move {
            let token = access_token(connect, oauth()).await?;
            let (url, body) = match cursor {
                Some(cursor) => (format!("{API}/files/list_folder/continue"), json!({ "cursor": cursor })),
                // The first sync starts at the root: everything cabinet doesn't have yet is new.
                None => (
                    format!("{API}/files/list_folder"),
                    json!({ "path": "", "recursive": true, "include_deleted": true, "limit": 500 }),
                ),
            };
            let body = send_json(laravel::http::client::post(url).token(token).json(body).accept_json()).await?;
            let mut changes = Changes::default();
            for entry in body.get("entries").and_then(Value::as_array).into_iter().flatten() {
                if entry.get(".tag").and_then(Value::as_str) == Some("deleted") {
                    let path = entry.get("path_lower").and_then(Value::as_str).unwrap_or_default();
                    if let Some(id) = recall_path(connect, path).await {
                        changes.deleted.push(id);
                    }
                    continue;
                }
                if entry.get(".tag").and_then(Value::as_str) == Some("folder") {
                    continue;
                }
                if let Some(item) = item_of(entry) {
                    changes.changed.push(item);
                }
            }
            changes.cursor = body.get("cursor").and_then(Value::as_str).map(str::to_owned);
            Ok(Some(changes))
        })
    }
}

/// One page of Dropbox entries.
fn page(body: &Value) -> RemotePage {
    let items = body
        .get("entries")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(item_of)
        .collect();
    let cursor = body
        .get("cursor")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .filter(|_| body.get("has_more").and_then(Value::as_bool) == Some(true));
    RemotePage { items, cursor }
}

/// A Dropbox entry as a remote item.
fn item_of(entry: &Value) -> Option<RemoteItem> {
    let id = entry.get("id").and_then(Value::as_str)?.to_owned();
    let name = entry.get("name").and_then(Value::as_str).unwrap_or_default().to_owned();
    let path = entry
        .get("path_lower")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let folder = entry.get(".tag").and_then(Value::as_str) == Some("folder");
    let mime: Option<String> = None;
    Some(RemoteItem {
        id,
        parent: path
            .rsplit_once('/')
            .map(|(parent, _)| parent.to_owned())
            .filter(|parent| !parent.is_empty()),
        name: name.clone(),
        folder,
        kind: if folder {
            Kind::Other
        } else {
            super::kind_of(mime.as_deref(), &name)
        },
        mime,
        size: entry.get("size").and_then(Value::as_u64).filter(|_| !folder),
        version: entry.get("rev").and_then(Value::as_str).map(str::to_owned),
        modified: entry.get("server_modified").and_then(Value::as_str).map(str::to_owned),
        web_url: entry
            .get("path_display")
            .and_then(Value::as_str)
            .map(|path| format!("https://www.dropbox.com/home{}", super::http::encode(path))),
    })
}

/// Dropbox speaks paths as well as IDs, so a deleted item's path finds the entry that had it.
async fn remember_paths(connect: &Connect, body: &Value) {
    use laravel::time::ToSpan as _;

    for entry in body.get("entries").and_then(Value::as_array).into_iter().flatten() {
        let (Some(path), Some(id)) = (
            entry.get("path_lower").and_then(Value::as_str),
            entry.get("id").and_then(Value::as_str),
        ) else {
            continue;
        };
        let key = format!("cabinet:connections:{}:dropbox:{path}", connect.connection_id);
        if let Err(error) = laravel::cache::put(&key, id, 1.days()).await {
            tracing::debug!(%error, "cabinet: couldn't remember a Dropbox path");
        }
    }
}

async fn recall_path(connect: &Connect, path: &str) -> Option<String> {
    let key = format!("cabinet:connections:{}:dropbox:{path}", connect.connection_id);
    laravel::cache::get::<String>(&key).await.ok().flatten()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_file_entry_carries_its_rev() {
        let item = item_of(&json!({
            ".tag": "file",
            "id": "id:abc",
            "name": "front.jpg",
            "path_lower": "/campaigns/front.jpg",
            "path_display": "/Campaigns/front.jpg",
            "size": 2_516_582,
            "rev": "015abc",
            "server_modified": "2026-12-10T09:00:00Z"
        }))
        .unwrap();
        assert_eq!(item.id, "id:abc");
        assert_eq!(item.name, "front.jpg");
        assert_eq!(item.version.as_deref(), Some("015abc"));
        assert_eq!(item.parent.as_deref(), Some("/campaigns"));
        assert_eq!(item.kind, Kind::Image);
        assert_eq!(item.size, Some(2_516_582));
    }

    #[test]
    fn a_listing_page_has_a_cursor_when_more_follows() {
        let body = json!({
            "entries": [{ ".tag": "folder", "id": "id:dir", "name": "Campaigns", "path_lower": "/campaigns" }],
            "cursor": "AAExample",
            "has_more": true
        });
        let page = page(&body);
        assert!(page.items[0].folder);
        assert_eq!(page.cursor.as_deref(), Some("AAExample"));
        assert_eq!(item_of(&body["entries"][0]).unwrap().id, "id:dir");
    }
}
