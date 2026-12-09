//! The `graph` connector: Microsoft Graph drives (`SharePoint`, `OneDrive`, and Teams, whose
//! files are in a `SharePoint` library or in a sender's `OneDrive`).
//!
//! A mount root lists the drives of the account. Inside a drive, an item's ID is `{drive}:{item}`.
//! Versions are `cTag`s, changes come from the delta query of each drive, and the feeds are
//! `@recent` and `@shared`.

use futures::future::BoxFuture;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::http::{encode, send_bytes, send_json, send_json_optional};
use super::oauth::{GraphOAuth, OAuth, access_token};
use super::{Capabilities, Changes, Connect, Connector, RemoteItem, RemotePage};
use crate::{Error, Kind, Result};

/// The base of the API.
const BASE: &str = "https://graph.microsoft.com/v1.0";

/// Microsoft Graph.
#[derive(Debug, Clone, Copy, Default)]
pub struct Graph;

impl Graph {
    /// The connector.
    pub fn new() -> Self {
        Self
    }
}

fn oauth() -> &'static dyn OAuth {
    &GraphOAuth
}

fn capabilities() -> Capabilities {
    Capabilities {
        thumbnails: true,
        changes: true,
        feeds: true,
        search: true,
        oauth: true,
    }
}

impl Connector for Graph {
    const NAME: &'static str = "graph";
    const LABEL: &'static str = "Microsoft 365";

    fn capabilities(&self) -> Capabilities {
        capabilities()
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
            let (url, drive) = match (folder, cursor) {
                (_, Some(cursor)) => (cursor.to_owned(), None),
                (None, None) => (format!("{BASE}/me/drives"), None),
                (Some(id), None) => {
                    let (drive, item) = split_id(id)?;
                    (
                        format!("{BASE}/drives/{drive}/items/{item}/children"),
                        Some(drive.to_owned()),
                    )
                }
            };
            let drives = folder.is_none() && cursor.is_none();
            let body = send_json(laravel::http::client::get(url).token(token).accept_json()).await?;
            Ok(page(&body, drive.as_deref(), drives))
        })
    }

    fn stat<'a>(&'a self, connect: &'a Connect, id: &'a str) -> BoxFuture<'a, Result<Option<RemoteItem>>> {
        Box::pin(async move {
            let (drive, item) = split_id(id)?;
            let token = access_token(connect, oauth()).await?;
            let url = format!("{BASE}/drives/{drive}/items/{item}");
            let Some(body) = send_json_optional(laravel::http::client::get(url).token(token).accept_json()).await?
            else {
                return Ok(None);
            };
            Ok(item_of(&body, Some(drive), false))
        })
    }

    fn read<'a>(&'a self, connect: &'a Connect, id: &'a str) -> BoxFuture<'a, Result<Vec<u8>>> {
        Box::pin(async move {
            let (drive, item) = split_id(id)?;
            let token = access_token(connect, oauth()).await?;
            let url = format!("{BASE}/drives/{drive}/items/{item}/content");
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
            let (drive, item) = split_id(id)?;
            let token = access_token(connect, oauth()).await?;
            let size = size.unwrap_or(120);
            let size = match () {
                () if size <= 64 => "small",
                () if size <= 120 => "medium",
                () => "large",
            };
            let url = format!("{BASE}/drives/{drive}/items/{item}/thumbnails/0/{size}");
            let Some(body) = send_json_optional(laravel::http::client::get(url).token(&token).accept_json()).await?
            else {
                return Ok(None);
            };
            let Some(url) = body.get("url").and_then(Value::as_str) else {
                return Ok(None);
            };
            // The thumbnail URL is pre-authorized and short-lived.
            Ok(Some(send_bytes(laravel::http::client::get(url)).await?))
        })
    }

    fn changes<'a>(&'a self, connect: &'a Connect, cursor: Option<&'a str>) -> BoxFuture<'a, Result<Option<Changes>>> {
        Box::pin(async move {
            let token = access_token(connect, oauth()).await?;
            let mut drives = match cursor {
                Some(cursor) => serde_json::from_str::<Vec<GraphDelta>>(cursor).unwrap_or_default(),
                None => drive_links(&token).await?,
            };
            let mut changes = Changes::default();
            for drive in &mut drives {
                let body = delta(&token, &drive.link).await?;
                for item in body.get("value").and_then(Value::as_array).into_iter().flatten() {
                    let Some(found) = item_of(item, Some(&drive.drive), false) else {
                        continue;
                    };
                    if item.get("deleted").is_some() {
                        changes.deleted.push(found.id);
                    } else if item.get("file").is_some() {
                        changes.changed.push(found);
                    }
                }
                if let Some(link) = body.get("@odata.deltaLink").and_then(Value::as_str) {
                    link.clone_into(&mut drive.link);
                }
            }
            changes.cursor = Some(serde_json::to_string(&drives)?);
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
                ("recent", None) => format!("{BASE}/me/drive/recent"),
                ("shared", None) => format!("{BASE}/me/drive/sharedWithMe"),
                _ => return Ok(None),
            };
            let body = send_json(laravel::http::client::get(url).token(token).accept_json()).await?;
            Ok(Some(page(&body, None, false)))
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
                None => format!("{BASE}/me/drive/root/search(q='{}')", encode(text)),
            };
            let body = send_json(laravel::http::client::get(url).token(token).accept_json()).await?;
            Ok(Some(page(&body, None, false)))
        })
    }
}

/// A drive and the delta link to ask from next time.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct GraphDelta {
    drive: String,
    link: String,
}

/// Every drive of the account, at the start of its delta.
async fn drive_links(token: &str) -> Result<Vec<GraphDelta>> {
    let mut links = Vec::new();
    let mut url = Some(format!("{BASE}/me/drives"));
    while let Some(next) = url {
        let body = send_json(laravel::http::client::get(next).token(token).accept_json()).await?;
        for drive in body.get("value").and_then(Value::as_array).into_iter().flatten() {
            let Some(id) = drive.get("id").and_then(Value::as_str) else {
                continue;
            };
            links.push(GraphDelta {
                drive: id.to_owned(),
                link: format!("{BASE}/drives/{id}/root/delta"),
            });
        }
        url = body.get("@odata.nextLink").and_then(Value::as_str).map(str::to_owned);
    }
    Ok(links)
}

/// Reads a delta, following its pages, so `@odata.deltaLink` is the answer.
async fn delta(token: &str, link: &str) -> Result<Value> {
    let mut body = send_json(laravel::http::client::get(link).token(token).accept_json()).await?;
    let mut guard = 0;
    while let Some(next) = body.get("@odata.nextLink").and_then(Value::as_str) {
        guard += 1;
        if guard > 100 {
            return Err(Error::Connector("the delta has too many pages".to_owned()));
        }
        body = send_json(laravel::http::client::get(next).token(token).accept_json()).await?;
    }
    Ok(body)
}

/// `{drive}:{item}`.
fn split_id(id: &str) -> Result<(&str, &str)> {
    id.split_once(':')
        .ok_or_else(|| Error::Rejected(format!("`{id}` is not a Microsoft Graph item ID")))
}

/// One page of Graph items.
fn page(body: &Value, drive: Option<&str>, drives: bool) -> RemotePage {
    let items = body
        .get("value")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|value| item_of(value, drive, drives))
        .collect();
    RemotePage {
        items,
        cursor: body.get("@odata.nextLink").and_then(Value::as_str).map(str::to_owned),
    }
}

/// A Graph drive item, or a drive of the account.
fn item_of(value: &Value, drive: Option<&str>, is_drive: bool) -> Option<RemoteItem> {
    let id = value.get("id").and_then(Value::as_str)?.to_owned();
    let drive = value
        .pointer("/parentReference/driveId")
        .and_then(Value::as_str)
        .or(drive);
    let id = if is_drive {
        id
    } else {
        match drive {
            Some(drive) => format!("{drive}:{id}"),
            None => id,
        }
    };
    let name = value.get("name").and_then(Value::as_str).unwrap_or_default().to_owned();
    let folder = is_drive || value.get("folder").is_some();
    let mime = value
        .pointer("/file/mimeType")
        .and_then(Value::as_str)
        .map(str::to_owned);
    Some(RemoteItem {
        id,
        parent: value
            .pointer("/parentReference/id")
            .and_then(Value::as_str)
            .map(|parent| match drive {
                Some(drive) => format!("{drive}:{parent}"),
                None => parent.to_owned(),
            }),
        name: name.clone(),
        folder,
        kind: if folder {
            Kind::Other
        } else {
            super::kind_of(mime.as_deref(), &name)
        },
        mime,
        size: value.get("size").and_then(Value::as_u64).filter(|_| !folder),
        version: value.get("cTag").and_then(Value::as_str).map(str::to_owned),
        modified: value
            .get("lastModifiedDateTime")
            .and_then(Value::as_str)
            .map(str::to_owned),
        web_url: value.get("webUrl").and_then(Value::as_str).map(str::to_owned),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_drive_item_keeps_its_drive() {
        let item = item_of(
            &json!({
                "id": "01ABC",
                "name": "front.jpg",
                "size": 2_516_582,
                "cTag": "\"c:{123},2\"",
                "lastModifiedDateTime": "2026-12-10T09:00:00Z",
                "webUrl": "https://acme.sharepoint.com/front.jpg",
                "file": { "mimeType": "image/jpeg" },
                "parentReference": { "driveId": "b!drive", "id": "01PQR" }
            }),
            None,
            false,
        )
        .unwrap();
        assert_eq!(item.id, "b!drive:01ABC");
        assert_eq!(item.parent.as_deref(), Some("b!drive:01PQR"));
        assert_eq!(item.kind, Kind::Image);
        assert_eq!(item.version.as_deref(), Some("\"c:{123},2\""));
        assert!(!item.folder);
    }

    #[test]
    fn a_deleted_delta_item_is_a_deletion() {
        let body = json!({
            "value": [
                { "id": "01PQR", "parentReference": { "driveId": "b!drive" }, "deleted": {} }
            ],
            "@odata.deltaLink": "https://graph.microsoft.com/v1.0/drives/b!drive/root/delta?token=x"
        });
        let item = item_of(&body["value"][0], Some("b!drive"), false).unwrap();
        assert_eq!(item.id, "b!drive:01PQR");
        assert!(body["value"][0].get("deleted").is_some());
    }

    #[test]
    fn a_page_carries_the_next_link_as_its_cursor() {
        let page = page(
            &json!({
                "value": [{ "id": "d1", "name": "OneDrive", "driveType": "personal" }],
                "@odata.nextLink": "https://graph.microsoft.com/v1.0/me/drives?$skiptoken=2"
            }),
            None,
            true,
        );
        assert_eq!(page.items[0].id, "d1");
        assert!(page.items[0].folder);
        assert_eq!(
            page.cursor.as_deref(),
            Some("https://graph.microsoft.com/v1.0/me/drives?$skiptoken=2")
        );
    }
}
