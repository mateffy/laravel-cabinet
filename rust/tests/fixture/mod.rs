//! The fixture app of the API conformance tests (`spec/conformance/api/*.json`).
//!
//! One `Contact` with the fixed folders `photos` (images, one entry) and `documents`, the roles
//! `cover`, `gallery` and `contract`, an authorizer that allows everything but the folder
//! `secret`, and a `test` connector with a fixed remote tree. Every runner builds it, so the same
//! request means the same thing in both packages.

#![allow(dead_code, reason = "each test crate uses a different subset of the fixture")]
#![allow(
    clippy::unused_async,
    clippy::unused_async_trait_impl,
    reason = "the fixture models answer from memory; the traits are async"
)]

use cabinet::actions::{ActionInput, ActionResult, ServerAction};
use cabinet::connectors::{Capabilities, Connect, Connector, RemoteItem, RemotePage};
use cabinet::{
    Action, Authorizer, CabinetServiceProvider, Entry, HasFolder, HasReferences, HasReferencesExt, Kind, Placeable,
    Target,
};
use futures::future::BoxFuture;
use laravel::foundation::{Application, ApplicationBuilder};
use laravel::http::{Request, StatusCode};
use serde_json::Value;

use crate::common::PDF;

/// The app key of the conformance tests (`spec/conformance/credentials.json`), so the signed
/// URLs and the credentials are the same in both packages.
pub(crate) const APP_KEY: &str = "base64:MDEyMzQ1Njc4OWFiY2RlZjAxMjM0NTY3ODlhYmNkZWY=";

/// The variants of the fixture app.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, cabinet::Variants)]
pub(crate) enum ContactVariant {
    /// 64 × 64 WebP.
    #[variant(cover(64, 64), format = Webp)]
    Thumb,
}

/// The fixed folders of the fixture app.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, cabinet::Folders)]
pub(crate) enum ContactFolder {
    /// Images, one entry at a time.
    #[folder("photos", accepts = [Image], single)]
    Photos,
    /// Pdf and documents.
    #[folder("documents", accepts = [Document, Pdf, Text])]
    Documents,
}

/// The roles of the fixture app: `cover` and `gallery`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, cabinet::References)]
pub(crate) enum ContactRef {
    /// One image.
    #[reference("cover", one, accepts = [Image])]
    Cover,
    /// Up to three images.
    #[reference("gallery", accepts = [Image], max = 3)]
    Gallery,
    /// One PDF, which can't be deleted while it is attached.
    #[reference("contract", one, accepts = [Pdf], on_delete = Restrict)]
    Contract,
}

/// A contact. The fixture app has two, without a table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Contact {
    /// Its ID.
    pub id: i64,
    /// Its name.
    pub name: String,
}

/// The ACME contact.
pub(crate) fn acme() -> Contact {
    Contact {
        id: 1,
        name: "Acme Corp".to_owned(),
    }
}

/// The Globex contact.
pub(crate) fn globex() -> Contact {
    Contact {
        id: 2,
        name: "Globex".to_owned(),
    }
}

fn contact_of_key(key: &str) -> Option<Contact> {
    [acme(), globex()]
        .into_iter()
        .find(|contact| contact.id.to_string() == key)
}

impl HasFolder for Contact {
    type Folders = ContactFolder;

    const BASE: &'static str = "contacts";

    fn folder_key(&self) -> String {
        self.id.to_string()
    }

    fn folder_label(&self) -> String {
        self.name.clone()
    }

    async fn find_for_folder(key: &str) -> laravel::Result<Option<Self>> {
        Ok(contact_of_key(key))
    }

    async fn list_for_folder() -> laravel::Result<Vec<Self>> {
        Ok(vec![acme(), globex()])
    }
}

impl Placeable for Contact {
    const TYPE: &'static str = "contact";

    fn record_key(&self) -> String {
        self.id.to_string()
    }

    fn record_title(&self) -> String {
        self.name.clone()
    }

    fn record_url(&self) -> Option<String> {
        Some(format!("/contacts/{}", self.id))
    }

    async fn find_record(key: &str) -> laravel::Result<Option<Self>> {
        Ok(contact_of_key(key))
    }
}

impl HasReferences for Contact {
    type References = ContactRef;
}

/// Allows everything but the folder `secret` and what is in it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ConformanceAuthorizer;

impl Authorizer for ConformanceAuthorizer {
    fn authorize<'a>(&'a self, _: &'a Request, action: Action, target: Target) -> BoxFuture<'a, laravel::Result<bool>> {
        Box::pin(async move {
            // The fixture refuses `Run(forbidden)`, whatever the entry, and the folder `secret`.
            let refused = matches!(&action, Action::Run(name) if name == "forbidden");
            Ok(!refused && target.folder.segments().next() != Some("secret"))
        })
    }
}

/// The `test` connector: a fixed remote tree, in memory.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct TestFiles;

/// The bytes of `front.png` and `logo.png`: a 1 × 1 PNG, the same in both packages.
pub(crate) const PIXEL_HEX: &str = "89504e470d0a1a0a0000000d4948445200000001000000010802000000907753de0000000c49444154789c63f8cfc0000003010100c9fe92ef0000000049454e44ae426082";

/// The pixels of [`PIXEL_HEX`].
fn pixel() -> Vec<u8> {
    hex::decode(PIXEL_HEX).expect("the fixture PNG is hex")
}

/// The remote items of the fixed tree.
fn test_items() -> Vec<RemoteItem> {
    let front = pixel();
    let logo = pixel();
    vec![
        RemoteItem {
            id: "d1".to_owned(),
            name: "Campaigns".to_owned(),
            folder: true,
            version: Some("v1".to_owned()),
            ..RemoteItem::default()
        },
        RemoteItem {
            id: "f1".to_owned(),
            name: "front.png".to_owned(),
            kind: Kind::Image,
            mime: Some("image/png".to_owned()),
            size: Some(front.len() as u64),
            version: Some("v1".to_owned()),
            modified: Some("2026-12-10T09:00:00Z".to_owned()),
            web_url: Some("https://test.example/f1".to_owned()),
            ..RemoteItem::default()
        },
        RemoteItem {
            id: "f2".to_owned(),
            name: "brief.pdf".to_owned(),
            kind: Kind::Pdf,
            mime: Some("application/pdf".to_owned()),
            size: Some(PDF.len() as u64),
            version: Some("v1".to_owned()),
            modified: Some("2026-12-10T09:00:00Z".to_owned()),
            web_url: Some("https://test.example/f2".to_owned()),
            ..RemoteItem::default()
        },
        RemoteItem {
            id: "f3".to_owned(),
            parent: Some("d1".to_owned()),
            name: "logo.png".to_owned(),
            kind: Kind::Image,
            mime: Some("image/png".to_owned()),
            size: Some(logo.len() as u64),
            version: Some("v1".to_owned()),
            modified: Some("2026-12-10T09:00:00Z".to_owned()),
            web_url: Some("https://test.example/f3".to_owned()),
            ..RemoteItem::default()
        },
    ]
}

/// Whose children a remote folder holds: the root is `None`.
fn test_children(parent: Option<&str>) -> Vec<RemoteItem> {
    test_items()
        .into_iter()
        .filter(|item| item.parent.as_deref() == parent)
        .collect()
}

/// The bytes of a remote item.
fn test_bytes(id: &str) -> Option<Vec<u8>> {
    match id {
        "f1" | "f3" => Some(pixel()),
        "f2" => Some(PDF.to_vec()),
        _ => None,
    }
}

impl Connector for TestFiles {
    const NAME: &'static str = "test";
    const LABEL: &'static str = "Test files";

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            thumbnails: true,
            ..Capabilities::default()
        }
    }

    fn list<'a>(
        &'a self,
        _: &'a Connect,
        folder: Option<&'a str>,
        _: Option<&'a str>,
    ) -> BoxFuture<'a, cabinet::Result<RemotePage>> {
        Box::pin(async move {
            Ok(RemotePage {
                items: test_children(folder),
                cursor: None,
            })
        })
    }

    fn stat<'a>(&'a self, _: &'a Connect, id: &'a str) -> BoxFuture<'a, cabinet::Result<Option<RemoteItem>>> {
        Box::pin(async move { Ok(test_items().into_iter().find(|item| item.id == id)) })
    }

    fn read<'a>(&'a self, _: &'a Connect, id: &'a str) -> BoxFuture<'a, cabinet::Result<Vec<u8>>> {
        Box::pin(async move {
            test_bytes(id).ok_or_else(|| cabinet::Error::Connector(format!("the test connector has nothing at `{id}`")))
        })
    }

    fn thumbnail<'a>(
        &'a self,
        _: &'a Connect,
        id: &'a str,
        _: Option<u32>,
    ) -> BoxFuture<'a, cabinet::Result<Option<Vec<u8>>>> {
        Box::pin(async move { Ok((id == "f1").then(|| b"thumbnail of front.png".to_vec())) })
    }
}

/// A custom action with an input and a result, for `actions.json`.
fn shout() -> ServerAction {
    ServerAction::new("shout", "Shout")
        .icon("megaphone")
        .many()
        .input(ActionInput::text("note", "Note"))
        .handle(|run| async move {
            let note = run
                .input_str("note")
                .ok_or_else(|| cabinet::Error::Rejected("give a note".to_owned()).into_laravel())?;
            Ok(ActionResult::new().message(format!("Shouted {note}")))
        })
}

/// An action that the authorizer always refuses, for `actions.json` and `access.json`.
fn forbidden() -> ServerAction {
    ServerAction::new("forbidden", "Forbidden").handle(|_| async { Ok(ActionResult::new().message("This never runs")) })
}

/// The fixture app's provider.
pub(crate) fn provider() -> CabinetServiceProvider {
    CabinetServiceProvider::new()
        .variants::<ContactVariant>()
        .model::<Contact>()
        .record::<Contact>()
        .references::<Contact>()
        .connector(TestFiles)
        .action(shout())
        .action(forbidden())
        .authorize(ConformanceAuthorizer)
}

/// The database of the fixture app, from `CABINET_TEST_DATABASE` or in memory.
fn database() -> String {
    match std::env::var("CABINET_TEST_DATABASE") {
        Ok(path) => format!("sqlite://{path}?mode=rwc"),
        Err(_) => "sqlite::memory:".to_owned(),
    }
}

/// The directory of the shared disk, next to the database file, when `CABINET_TEST_DATABASE` is
/// set: the cross-database tests read each other's bytes there.
fn shared_files() -> Option<String> {
    let database = std::env::var("CABINET_TEST_DATABASE").ok()?;
    let parent = std::path::Path::new(&database).parent()?;
    let root = parent.join("files");
    std::fs::create_dir_all(&root).ok()?;
    Some(root.to_string_lossy().into_owned())
}

/// The fixture app, with its own routes for the reference tests.
pub(crate) fn configure() -> ApplicationBuilder {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_env("APP_KEY", APP_KEY)
        .with_env("DATABASE_URL", database())
        .with_config(|config, _| {
            if let Some(root) = shared_files() {
                let mut filesystems: laravel::config::filesystems::Filesystems = config
                    .get::<laravel::config::filesystems::Filesystems>()
                    .cloned()
                    .unwrap_or_default();
                filesystems.add_disk("local", laravel::config::filesystems::LocalDisk::new(root));
                config.set(filesystems);
            }
        })
        .with_envs([
            ("CABINET_GRAPH_CLIENT_ID", "graph-client"),
            ("CABINET_GRAPH_CLIENT_SECRET", "graph-secret"),
            ("CABINET_DROPBOX_KEY", "dropbox-key"),
            ("CABINET_DROPBOX_SECRET", "dropbox-secret"),
            ("CABINET_GOOGLE_CLIENT_ID", "google-client"),
            ("CABINET_GOOGLE_CLIENT_SECRET", "google-secret"),
        ])
        .with_providers(|providers| {
            providers.add(provider());
        })
        .with_routing(|routing, _| {
            routing.web(|route| {
                route.post("/_test/references/attach", attach_reference);
                route.post("/_test/references/sync", sync_reference);
                route.post("/_test/references/detach", detach_reference);
            });
        })
}

/// The fixture app, migrated and empty.
pub(crate) fn create() -> Application {
    configure().refresh_database().create()
}

/// The fixture app on the database that `CABINET_TEST_DATABASE` names, without migrating it: the
/// cross-database tests open what the other package wrote.
pub(crate) fn open() -> Application {
    configure().create()
}

fn contact_from(body: &Value) -> laravel::Result<Contact> {
    let key = body
        .get("key")
        .and_then(Value::as_str)
        .ok_or_else(|| laravel::Error::msg("the fixture endpoint needs a `key`"))?;
    contact_of_key(key).ok_or_else(|| laravel::Error::msg(format!("no contact `{key}`")))
}

fn role_from(body: &Value) -> laravel::Result<ContactRef> {
    match body.get("role").and_then(Value::as_str) {
        Some("cover") => Ok(ContactRef::Cover),
        Some("gallery") => Ok(ContactRef::Gallery),
        Some("contract") => Ok(ContactRef::Contract),
        other => Err(laravel::Error::msg(format!("no role `{}`", other.unwrap_or("")))),
    }
}

fn ids_from(body: &Value) -> Vec<String> {
    body.get("entries")
        .and_then(Value::as_array)
        .map_or_else(Vec::new, |ids| {
            ids.iter()
                .filter_map(|id| id.as_str().map(str::to_owned))
                .collect::<Vec<_>>()
        })
}

/// Attaches one entry to a role of a fixture contact.
async fn attach_reference(request: Request) -> laravel::Result<StatusCode> {
    let body: Value = request.parse()?;
    let contact = contact_from(&body)?;
    let role = role_from(&body)?;
    let id = ids_from(&body)
        .into_iter()
        .next()
        .ok_or_else(|| laravel::Error::msg("the fixture endpoint needs an entry"))?;
    let entry = Entry::find_or_fail(&id).await.map_err(cabinet::Error::into_laravel)?;
    contact.references(role).attach_for(&request, &entry).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Makes a role hold exactly these entries, in this order.
async fn sync_reference(request: Request) -> laravel::Result<StatusCode> {
    let body: Value = request.parse()?;
    let contact = contact_from(&body)?;
    let role = role_from(&body)?;
    let ids = ids_from(&body);
    contact.references(role).sync_for(&request, &ids).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Removes one entry from a role of a fixture contact.
async fn detach_reference(request: Request) -> laravel::Result<StatusCode> {
    let body: Value = request.parse()?;
    let contact = contact_from(&body)?;
    let role = role_from(&body)?;
    let id = ids_from(&body)
        .into_iter()
        .next()
        .ok_or_else(|| laravel::Error::msg("the fixture endpoint needs an entry"))?;
    let entry = Entry::find_or_fail(&id).await.map_err(cabinet::Error::into_laravel)?;
    contact
        .references(role)
        .detach(&entry)
        .await
        .map_err(cabinet::Error::into_laravel)?;
    Ok(StatusCode::NO_CONTENT)
}
