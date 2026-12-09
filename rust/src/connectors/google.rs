//! The `google` connector: Google Drive.
//!
//! Identity is the file ID, versions are `version`s, changes come from `changes.list`, and the
//! feeds are `@recent` and `@shared`.

use futures::future::BoxFuture;
use serde_json::Value;

use super::http::{encode, send_bytes, send_json, send_json_missing};
use super::oauth::{GoogleOAuth, OAuth, access_token};
use super::{Capabilities, Changes, Connect, Connector, RemoteItem, RemotePage};
use crate::{Error, Kind, Result};

/// The base of the API.
const BASE: &str = "https://www.googleapis.com/drive/v3";
/// The fields of a file that a remote item needs.
const FIELDS: &str = "id,name,mimeType,size,version,modifiedTime,webViewLink,parents,trashed,sharedWithMeTime";
/// The MIME type of a folder.
const FOLDER: &str = "application/vnd.google-apps.folder";

/// Google Drive.
#[derive(Debug, Clone, Copy, Default)]
pub struct Google;

impl Google {
    /// The connector.
    pub fn new() -> Self {
        Self
    }
}

fn oauth() -> &'static dyn OAuth {
    &GoogleOAuth
}

impl Connector for Google {
    const NAME: &'static str = "google";
    const LABEL: &'static str = "Google Drive";

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            thumbnails: true,
            changes: true,
            feeds: true,
            search: true,
            oauth: true,
        }
    }

    fn feeds(&self) -> &'static [&'static str] {
        &["recent", "shared"]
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
            let url = match cursor {
                Some(cursor) => cursor.to_owned(),
                None => files_url(&format!("'{}' in parents and trashed=false", folder.unwrap_or("root"))),
            };
            let body = send_json(laravel::http::client::get(url).token(token).accept_json()).await?;
            Ok(page(&body))
        })
    }

    fn stat<'a>(&'a self, connect: &'a Connect, id: &'a str) -> BoxFuture<'a, Result<Option<RemoteItem>>> {
        Box::pin(async move { stat_item(connect, id).await })
    }

    fn read<'a>(&'a self, connect: &'a Connect, id: &'a str) -> BoxFuture<'a, Result<Vec<u8>>> {
        Box::pin(async move {
            let token = access_token(connect, oauth()).await?;
            // A Google-native file has no bytes: export it as a PDF (or a PNG), as the PHP
            // package does.
            let url = match native_export(connect, id).await? {
                Some(export) => format!("{BASE}/files/{}/export?mimeType={}", encode(id), encode(export)),
                None => format!("{BASE}/files/{}?alt=media&supportsAllDrives=true", encode(id)),
            };
            send_bytes(laravel::http::client::get(url).token(token)).await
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
            let size = size.unwrap_or(200).clamp(16, 2048);
            let url = format!("{BASE}/files/{}/thumbnail?sz=w{size}", encode(id));
            Ok(Some(send_bytes(laravel::http::client::get(url).token(token)).await?))
        })
    }

    fn changes<'a>(&'a self, connect: &'a Connect, cursor: Option<&'a str>) -> BoxFuture<'a, Result<Option<Changes>>> {
        Box::pin(async move {
            let token = access_token(connect, oauth()).await?;
            let mut cursor = if let Some(cursor) = cursor {
                cursor.to_owned()
            } else {
                let body = send_json(
                    laravel::http::client::get(format!("{BASE}/changes/startPageToken"))
                        .token(&token)
                        .accept_json(),
                )
                .await?;
                body.get("startPageToken")
                    .and_then(Value::as_str)
                    .ok_or_else(|| Error::Connector("Google Drive didn't give a start page token".to_owned()))?
                    .to_owned()
            };
            let mut changes = Changes::default();
            loop {
                let url = format!(
                    "{BASE}/changes?pageToken={}&fields=changes(fileId,removed,file({FIELDS})),nextPageToken,newStartPageToken&pageSize=200&supportsAllDrives=true",
                    encode(&cursor)
                );
                let body = send_json(laravel::http::client::get(url).token(&token).accept_json()).await?;
                for change in body.get("changes").and_then(Value::as_array).into_iter().flatten() {
                    if change.get("removed").and_then(Value::as_bool) == Some(true) {
                        if let Some(id) = change.get("fileId").and_then(Value::as_str) {
                            changes.deleted.push(id.to_owned());
                        }
                        continue;
                    }
                    if let Some(item) = change.get("file").and_then(item_of).filter(|item| !item.folder) {
                        changes.changed.push(item);
                    }
                }
                if let Some(next) = body.get("nextPageToken").and_then(Value::as_str) {
                    next.clone_into(&mut cursor);
                } else {
                    if let Some(token) = body.get("newStartPageToken").and_then(Value::as_str) {
                        token.clone_into(&mut cursor);
                    }
                    break;
                }
            }
            changes.cursor = Some(cursor);
            Ok(Some(changes))
        })
    }

    fn feed<'a>(
        &'a self,
        connect: &'a Connect,
        name: &'a str,
        cursor: Option<&'a str>,
    ) -> BoxFuture<'a, Result<Option<RemotePage>>> {
        Box::pin(async move {
            let token = access_token(connect, oauth()).await?;
            let url = match (name, cursor) {
                (_, Some(cursor)) => cursor.to_owned(),
                ("recent", None) => format!(
                    "{BASE}/files?q=trashed=false&orderBy=modifiedTime desc&pageSize=100&fields=files({FIELDS}),nextPageToken&supportsAllDrives=true"
                ),
                ("shared", None) => files_url("sharedWithMe=true and trashed=false"),
                _ => return Ok(None),
            };
            let body = send_json(laravel::http::client::get(url).token(token).accept_json()).await?;
            Ok(Some(page(&body)))
        })
    }

    fn search<'a>(
        &'a self,
        connect: &'a Connect,
        text: &'a str,
        cursor: Option<&'a str>,
    ) -> BoxFuture<'a, Result<Option<RemotePage>>> {
        Box::pin(async move {
            let token = access_token(connect, oauth()).await?;
            let url = match cursor {
                Some(cursor) => cursor.to_owned(),
                None => files_url(&format!(
                    "name contains '{}' and trashed=false",
                    text.replace('\'', "\\'")
                )),
            };
            let body = send_json(laravel::http::client::get(url).token(token).accept_json()).await?;
            Ok(Some(page(&body)))
        })
    }
}

/// One file, or `None` when it doesn't exist.
async fn stat_item(connect: &Connect, id: &str) -> Result<Option<RemoteItem>> {
    let token = access_token(connect, oauth()).await?;
    let url = format!("{BASE}/files/{}?fields={FIELDS}&supportsAllDrives=true", encode(id));
    let body = send_json_missing(laravel::http::client::get(url).token(token).accept_json(), &[404]).await?;
    Ok(body.as_ref().and_then(item_of))
}

/// The export format of the file, when it is Google-native and has no bytes of its own.
async fn native_export(connect: &Connect, id: &str) -> Result<Option<&'static str>> {
    let token = access_token(connect, oauth()).await?;
    let url = format!("{BASE}/files/{}?fields=mimeType&supportsAllDrives=true", encode(id));
    let body = send_json_missing(laravel::http::client::get(url).token(token).accept_json(), &[404]).await?;
    Ok(body
        .as_ref()
        .and_then(|body| body.get("mimeType"))
        .and_then(Value::as_str)
        .and_then(export_mime))
}

/// The format that a Google-native file is exported in, or `None` for a file with bytes.
fn export_mime(mime: &str) -> Option<&'static str> {
    match mime {
        "application/vnd.google-apps.drawing" => Some("image/png"),
        mime if mime.starts_with("application/vnd.google-apps.") => Some("application/pdf"),
        _ => None,
    }
}

/// The URL of a files query with `q`.
fn files_url(query: &str) -> String {
    format!(
        "{BASE}/files?q={}&pageSize=200&fields=files({FIELDS}),nextPageToken&supportsAllDrives=true&includeItemsFromAllDrives=true",
        encode(query)
    )
}

/// One page of files. The next page is the cursor.
fn page(body: &Value) -> RemotePage {
    let items = body
        .get("files")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(item_of)
        .collect();
    RemotePage {
        items,
        cursor: body.get("nextPageToken").and_then(Value::as_str).map(|token| {
            format!(
                "{BASE}/files?pageToken={}&pageSize=200&fields=files({FIELDS}),nextPageToken&supportsAllDrives=true&includeItemsFromAllDrives=true",
                encode(token)
            )
        }),
    }
}

/// A Drive file as a remote item.
fn item_of(file: &Value) -> Option<RemoteItem> {
    let id = file.get("id").and_then(Value::as_str)?.to_owned();
    let name = file.get("name").and_then(Value::as_str).unwrap_or_default().to_owned();
    let mime = file.get("mimeType").and_then(Value::as_str).map(str::to_owned);
    let folder = mime.as_deref() == Some(FOLDER);
    // A Google-native file is served as the export, so the item reports that form.
    let mime = mime.map(|mime| export_mime(&mime).map_or(mime, str::to_owned));
    let size = file
        .get("size")
        .and_then(Value::as_str)
        .and_then(|size| size.parse::<u64>().ok())
        .filter(|_| !folder);
    Some(RemoteItem {
        id,
        parent: file
            .get("parents")
            .and_then(Value::as_array)
            .and_then(|parents| parents.first())
            .and_then(Value::as_str)
            .map(str::to_owned),
        name: name.clone(),
        folder,
        kind: if folder {
            Kind::Other
        } else {
            super::kind_of(mime.as_deref(), &name)
        },
        mime,
        size,
        version: file.get("version").and_then(Value::as_str).map(str::to_owned),
        modified: file.get("modifiedTime").and_then(Value::as_str).map(str::to_owned),
        web_url: file.get("webViewLink").and_then(Value::as_str).map(str::to_owned),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use laravel::http::client::{self, response};
    use serde_json::json;

    fn connect() -> Connect {
        Connect::for_test(&json!({ "access_token": "google-token" }))
    }

    #[test]
    fn the_connector_describes_itself() {
        let connector = Google::new();
        assert!(connector.capabilities().thumbnails && connector.capabilities().changes);
        assert_eq!(connector.feeds(), ["recent", "shared"]);
        assert!(connector.oauth().is_some());
        assert_eq!(connector.identity(), crate::connectors::Identity::Id);
    }

    #[test]
    fn lists_a_folder_and_its_next_page() {
        crate::test_support::in_app(async || {
            let http = client::fake()
                .with("pageToken=*", json!({ "files": [] }))
                .with(
                    "files?q=*",
                    json!({
                        "files": [
                            { "id": "1AbC", "name": "front.jpg", "mimeType": "image/jpeg", "size": "25", "version": "42" },
                            { "id": "1Dir", "name": "Campaigns", "mimeType": FOLDER, "version": "7" },
                            { "id": "1Doc", "name": "Notes", "mimeType": "application/vnd.google-apps.document", "version": "9" }
                        ],
                        "nextPageToken": "NEXT"
                    }),
                );
            let page = Google::new().list(&connect(), Some("folder-1"), None).await.unwrap();
            assert_eq!(page.items.len(), 3);
            assert_eq!(page.items[0].kind, Kind::Image);
            assert!(page.items[1].folder);
            assert_eq!(page.items[2].mime.as_deref(), Some("application/pdf"));
            assert!(page.cursor.as_deref().unwrap().contains("pageToken=NEXT"));
            http.assert_sent(|request| request.has_header("authorization", "Bearer google-token"));

            let page = Google::new()
                .list(&connect(), None, page.cursor.as_deref())
                .await
                .unwrap();
            assert_eq!(page.items.len(), 0);
            assert!(page.cursor.is_none());
        });
    }

    #[test]
    fn stats_a_file_and_treats_a_404_as_missing() {
        crate::test_support::in_app(async || {
            let _http = client::fake().with(
                "files/1AbC*",
                json!({ "id": "1AbC", "name": "front.jpg", "mimeType": "image/jpeg", "size": "25", "version": "42" }),
            );
            let item = Google::new().stat(&connect(), "1AbC").await.unwrap().unwrap();
            assert_eq!(item.name, "front.jpg");
        });
        crate::test_support::in_app(async || {
            let _http = client::fake().with("files/1Gone*", response().status(404).json(json!({ "error": {} })));
            assert!(Google::new().stat(&connect(), "1Gone").await.unwrap().is_none());
        });
    }

    #[test]
    fn reads_bytes_and_exports_native_files() {
        crate::test_support::in_app(async || {
            let http = client::fake()
                .with(
                    "fields=mimeType*",
                    json!({ "mimeType": "application/vnd.google-apps.document" }),
                )
                .with("export*", response().body(b"PDF".to_vec()));
            assert_eq!(Google::new().read(&connect(), "1Doc").await.unwrap(), b"PDF");
            http.assert_sent(|request| request.url().contains("/export?mimeType=application%2Fpdf"));
        });
        crate::test_support::in_app(async || {
            let _http = client::fake()
                .with("fields=mimeType*", json!({ "mimeType": "application/pdf" }))
                .with("alt=media*", response().body(b"BYTES".to_vec()));
            assert_eq!(Google::new().read(&connect(), "1AbC").await.unwrap(), b"BYTES");
        });
        crate::test_support::in_app(async || {
            let _http = client::fake()
                .with("fields=mimeType*", response().status(404).json(json!({ "error": {} })))
                .with("alt=media*", response().body(b"BYTES".to_vec()));
            assert_eq!(Google::new().read(&connect(), "1Gone").await.unwrap(), b"BYTES");
        });
        assert_eq!(export_mime("application/vnd.google-apps.drawing"), Some("image/png"));
    }

    #[test]
    fn makes_thumbnails_with_clamped_sizes() {
        crate::test_support::in_app(async || {
            let http = client::fake().with("thumbnail*", response().body(b"PNG".to_vec()));
            let connector = Google::new();
            let connect = connect();
            assert_eq!(
                connector.thumbnail(&connect, "1AbC", None).await.unwrap().unwrap(),
                b"PNG"
            );
            assert_eq!(
                connector.thumbnail(&connect, "1AbC", Some(1)).await.unwrap().unwrap(),
                b"PNG"
            );
            assert_eq!(
                connector
                    .thumbnail(&connect, "1AbC", Some(5000))
                    .await
                    .unwrap()
                    .unwrap(),
                b"PNG"
            );
            let sent = http.sent();
            assert!(sent[0].url().contains("sz=w200"), "{}", sent[0].url());
            assert!(sent[1].url().contains("sz=w16"), "{}", sent[1].url());
            assert!(sent[2].url().contains("sz=w2048"), "{}", sent[2].url());
        });
    }

    #[test]
    fn reads_the_change_feed_over_http() {
        crate::test_support::in_app(async || {
            let _http = client::fake()
                .with("changes/startPageToken", json!({ "startPageToken": "10" }))
                .with("pageToken=11*", json!({ "changes": [], "newStartPageToken": "12" }))
                .with(
                    "pageToken=10*",
                    json!({
                        "changes": [
                            { "fileId": "1Gone", "removed": true },
                            { "removed": true },
                            { "fileId": "1AbC", "file": { "id": "1AbC", "name": "front.jpg", "mimeType": "image/jpeg", "version": "42" } },
                            { "fileId": "1Dir", "file": { "id": "1Dir", "name": "Campaigns", "mimeType": FOLDER, "version": "7" } }
                        ],
                        "nextPageToken": "11"
                    }),
                );
            let changes = Google::new().changes(&connect(), None).await.unwrap().unwrap();
            assert_eq!(changes.deleted, ["1Gone"]);
            assert_eq!(changes.changed.len(), 1);
            assert_eq!(changes.changed[0].id, "1AbC");
            assert_eq!(changes.cursor.as_deref(), Some("12"));
        });
    }

    #[test]
    fn a_change_feed_without_a_start_token_fails() {
        crate::test_support::in_app(async || {
            let _http = client::fake().with("changes/startPageToken", json!({}));
            let error = Google::new().changes(&connect(), None).await.unwrap_err();
            assert!(matches!(error, Error::Connector(_)), "{error}");
        });
    }

    #[test]
    fn a_cursor_skips_the_start_page() {
        crate::test_support::in_app(async || {
            let _http = client::fake().with("pageToken=10*", json!({ "changes": [], "newStartPageToken": "12" }));
            let changes = Google::new().changes(&connect(), Some("10")).await.unwrap().unwrap();
            assert_eq!(changes.cursor.as_deref(), Some("12"));
        });
    }

    #[test]
    fn feeds_the_recent_and_shared_files_and_searches() {
        crate::test_support::in_app(async || {
            let http = client::fake()
                .with("pageToken=*", json!({ "files": [] }))
                .with(
                    "orderBy=modifiedTime*",
                    json!({ "files": [{ "id": "1New", "name": "new.jpg", "mimeType": "image/jpeg" }] }),
                )
                .with(
                    "q=sharedWithMe*",
                    json!({ "files": [{ "id": "1Share", "name": "share.jpg", "mimeType": "image/jpeg" }] }),
                )
                .with(
                    "name+contains*",
                    json!({ "files": [{ "id": "1Found", "name": "found.jpg", "mimeType": "image/jpeg" }] }),
                );
            let connector = Google::new();
            let connect = connect();
            let recent = connector.feed(&connect, "recent", None).await.unwrap().unwrap();
            assert_eq!(recent.items[0].id, "1New");
            let shared = connector.feed(&connect, "shared", None).await.unwrap().unwrap();
            assert_eq!(shared.items[0].id, "1Share");
            assert!(connector.feed(&connect, "unknown", None).await.unwrap().is_none());
            let page = connector
                .feed(
                    &connect,
                    "recent",
                    Some("https://www.googleapis.com/drive/v3/files?pageToken=OLD"),
                )
                .await
                .unwrap()
                .unwrap();
            assert_eq!(page.items.len(), 0);
            let found = connector.search(&connect, "front'jpg", None).await.unwrap().unwrap();
            assert_eq!(found.items[0].id, "1Found");
            http.assert_sent(|request| request.url().contains("name+contains+%27front%5C%27jpg%27"));
        });
    }

    #[test]
    fn a_search_cursor_asks_the_next_page() {
        crate::test_support::in_app(async || {
            let _http = client::fake().with("pageToken=OLD*", json!({ "files": [] }));
            let page = Google::new()
                .search(
                    &connect(),
                    "x",
                    Some("https://www.googleapis.com/drive/v3/files?pageToken=OLD"),
                )
                .await
                .unwrap()
                .unwrap();
            assert_eq!(page.items.len(), 0);
        });
    }

    #[test]
    fn a_drive_file_carries_its_version() {
        let item = item_of(&json!({
            "id": "1AbC",
            "name": "front.jpg",
            "mimeType": "image/jpeg",
            "size": "2516582",
            "version": "42",
            "modifiedTime": "2026-12-10T09:00:00.000Z",
            "webViewLink": "https://drive.google.com/file/d/1AbC/view",
            "parents": ["0PqR"]
        }))
        .unwrap();
        assert_eq!(item.id, "1AbC");
        assert_eq!(item.kind, Kind::Image);
        assert_eq!(item.version.as_deref(), Some("42"));
        assert_eq!(item.size, Some(2_516_582));
        assert_eq!(item.parent.as_deref(), Some("0PqR"));
    }

    #[test]
    fn a_google_native_file_reports_its_export() {
        let item = item_of(&json!({
            "id": "1Doc",
            "name": "Notes",
            "mimeType": "application/vnd.google-apps.document",
            "version": "9",
            "modifiedTime": "2026-12-10T09:00:00.000Z"
        }))
        .unwrap();
        assert_eq!(item.kind, Kind::Pdf);
        assert_eq!(item.mime.as_deref(), Some("application/pdf"));
        assert_eq!(item.size, None);
        assert_eq!(
            export_mime("application/vnd.google-apps.spreadsheet"),
            Some("application/pdf")
        );
        assert_eq!(export_mime("application/vnd.google-apps.drawing"), Some("image/png"));
        assert_eq!(export_mime("application/pdf"), None);
    }

    #[test]
    fn a_folder_is_marked_and_has_no_size() {
        let item = item_of(&json!({ "id": "1Dir", "name": "Campaigns", "mimeType": FOLDER, "version": "7" })).unwrap();
        assert!(item.folder);
        assert_eq!(item.size, None);
    }

    #[test]
    fn a_page_points_at_the_next_one() {
        let page = page(&json!({
            "files": [{ "id": "1AbC", "name": "a.txt", "mimeType": "text/plain", "version": "1" }],
            "nextPageToken": "~!!token"
        }));
        assert_eq!(page.items.len(), 1);
        let cursor = page.cursor.unwrap();
        assert!(cursor.contains("pageToken=") && cursor.contains("token"), "{cursor}");
    }
}
