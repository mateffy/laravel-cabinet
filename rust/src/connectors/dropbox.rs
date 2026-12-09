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
    use laravel::http::client::{self, response};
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

    fn connect() -> Connect {
        Connect::for_test(&json!({ "access_token": "dbx-token" }))
    }

    #[test]
    fn the_connector_describes_itself() {
        let connector = Dropbox::new();
        assert!(connector.capabilities().thumbnails && connector.capabilities().changes);
        assert!(connector.feeds().is_empty() && !connector.capabilities().search);
        assert!(connector.oauth().is_some());
    }

    #[test]
    fn lists_a_folder_over_http_and_remembers_its_paths() {
        crate::test_support::in_app(async || {
            let http = client::fake()
                .with(
                    "list_folder/continue",
                    json!({ "entries": [], "cursor": "AAExample", "has_more": false }),
                )
                .with(
                    "files/list_folder",
                    json!({
                        "entries": [
                            { ".tag": "folder", "id": "id:dir", "name": "Campaigns", "path_lower": "/campaigns" },
                            { ".tag": "file", "id": "id:file", "name": "front.jpg", "path_lower": "/campaigns/front.jpg",
                              "size": 2_516_582, "rev": "015abc", "server_modified": "2026-12-10T09:00:00Z" }
                        ],
                        "cursor": "AAExample",
                        "has_more": true
                    }),
                );
            let connect = connect();
            let page = Dropbox::new().list(&connect, Some("/Campaigns"), None).await.unwrap();
            assert_eq!(page.items.len(), 2);
            assert!(page.items[0].folder);
            assert_eq!(page.items[1].version.as_deref(), Some("015abc"));
            assert_eq!(page.cursor.as_deref(), Some("AAExample"));
            http.assert_sent(|request| request.has_header("authorization", "Bearer dbx-token"));

            let page = Dropbox::new().list(&connect, None, Some("AAExample")).await.unwrap();
            assert_eq!(page.items.len(), 0);
            assert!(page.cursor.is_none());
            assert!(
                http.sent()
                    .iter()
                    .any(|request| request.url().contains("list_folder/continue"))
            );
        });
    }

    #[test]
    fn stats_an_item_over_http() {
        crate::test_support::in_app(async || {
            let http = client::fake().with(
                "files/get_metadata",
                json!({ ".tag": "file", "id": "id:file", "name": "front.jpg", "path_lower": "/front.jpg" }),
            );
            let item = Dropbox::new().stat(&connect(), "id:file").await.unwrap().unwrap();
            assert_eq!(item.name, "front.jpg");
            assert_eq!(item.kind, Kind::Image);
            http.assert_sent(|request| request.has_header("authorization", "Bearer dbx-token"));
        });
    }

    #[test]
    fn a_409_from_stat_is_a_missing_item() {
        crate::test_support::in_app(async || {
            let _http = client::fake().with("files/get_metadata", response().status(409).body("{\"error\":{}}"));
            assert!(Dropbox::new().stat(&connect(), "id:gone").await.unwrap().is_none());
        });
    }

    #[test]
    fn downloads_bytes_over_http() {
        crate::test_support::in_app(async || {
            let http = client::fake().with("files/download", response().body(b"BYTES".to_vec()));
            assert_eq!(Dropbox::new().read(&connect(), "id:file").await.unwrap(), b"BYTES");
            http.assert_sent(|request| request.has_header("dropbox-api-arg", "{\"path\":\"id:file\"}"));
        });
    }

    #[test]
    fn makes_thumbnails_at_every_size() {
        crate::test_support::in_app(async || {
            let http = client::fake().with("get_thumbnail_v2", response().body(b"JPEG".to_vec()));
            let connector = Dropbox::new();
            let connect = connect();
            for size in [
                None,
                Some(1),
                Some(48),
                Some(100),
                Some(200),
                Some(400),
                Some(600),
                Some(800),
                Some(2000),
            ] {
                assert_eq!(
                    connector.thumbnail(&connect, "id:file", size).await.unwrap().unwrap(),
                    b"JPEG"
                );
            }
            http.assert_sent_count(9);
        });
    }

    #[test]
    fn reads_the_change_feed_over_http() {
        crate::test_support::in_app(async || {
            let _http = client::fake()
                .with("list_folder/continue", json!({ "entries": [], "cursor": "CURSOR2" }))
                .with(
                    "files/list_folder",
                    json!({
                        "entries": [
                            { ".tag": "file", "id": "id:file", "name": "front.jpg", "path_lower": "/campaigns/front.jpg" },
                            { ".tag": "deleted", "path_lower": "/campaigns/front.jpg" },
                            { ".tag": "deleted", "path_lower": "/never-seen.jpg" },
                            { ".tag": "folder", "id": "id:dir", "name": "Campaigns", "path_lower": "/campaigns" },
                            { ".tag": "file", "id": "id:new", "name": "new.jpg", "path_lower": "/new.jpg" },
                            { ".tag": "file" }
                        ],
                        "cursor": "CURSOR1"
                    }),
                );
            let connect = connect();
            // A listing remembers the paths, so a deletion can name the item by its path.
            Dropbox::new().list(&connect, None, None).await.unwrap();

            let changes = Dropbox::new().changes(&connect, None).await.unwrap().unwrap();
            assert_eq!(changes.deleted, ["id:file"]);
            assert_eq!(changes.changed.len(), 2);
            assert_eq!(changes.cursor.as_deref(), Some("CURSOR1"));

            let changes = Dropbox::new()
                .changes(&connect, Some("CURSOR1"))
                .await
                .unwrap()
                .unwrap();
            assert!(changes.changed.is_empty() && changes.deleted.is_empty());
            assert_eq!(changes.cursor.as_deref(), Some("CURSOR2"));
        });
    }

    #[test]
    fn refreshes_an_expired_access_token() {
        crate::test_support::in_app(async || {
            let http = client::fake()
                .with(
                    "oauth2/token",
                    response().json(json!({ "access_token": "fresh", "expires_in": 3600 })),
                )
                .with("files/list_folder", json!({ "entries": [] }));
            let connect = Connect::for_test(&json!({
                "access_token": "stale",
                "refresh_token": "refresh",
                "expires_at": 0
            }));
            let page = Dropbox::new().list(&connect, None, None).await.unwrap();
            assert_eq!(page.items.len(), 0);
            let credentials = connect.credentials();
            assert_eq!(credentials["access_token"], "fresh");
            assert_eq!(credentials["refresh_token"], "refresh");
            http.assert_sent(|request| request.url().contains("oauth2/token"));
        });
    }

    #[test]
    fn a_connection_without_a_refresh_token_cannot_call_the_api() {
        crate::test_support::in_app(async || {
            let _http = client::fake();
            let connect = Connect::for_test(&json!({ "access_token": "stale", "expires_at": 0 }));
            let error = Dropbox::new().list(&connect, None, None).await.unwrap_err();
            assert!(matches!(error, crate::Error::Unauthorized(_)), "{error}");
        });
    }

    #[test]
    fn a_refresh_without_an_access_token_is_unauthorized() {
        crate::test_support::in_app(async || {
            let _http = client::fake().with("oauth2/token", response().json(json!({ "expires_in": 3600 })));
            let connect = Connect::for_test(&json!({ "refresh_token": "refresh" }));
            let error = Dropbox::new().list(&connect, None, None).await.unwrap_err();
            assert!(matches!(error, crate::Error::Unauthorized(_)), "{error}");
        });
    }
}
