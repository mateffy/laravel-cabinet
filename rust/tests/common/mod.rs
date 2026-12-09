//! The test app: two contacts with fixed folders, shared fixed folders, typed variants, YouTube,
//! links with a `spotify` scheme, contracts that can be placed in folders, and listings with
//! roles.
//!
//! `CABINET_TEST_DATABASE` selects the database; by default, an in-memory SQLite database for each
//! test. In CI: `postgres://postgres@127.0.0.1:5432/cabinet_test` or
//! `mysql://root:secret@127.0.0.1:33306/cabinet_test`.

#![allow(dead_code, reason = "each test crate uses a different subset of these helpers")]
#![allow(
    clippy::unused_async,
    clippy::unused_async_trait_impl,
    reason = "the test models answer from memory; the traits are async"
)]
#![allow(
    clippy::cast_possible_truncation,
    clippy::trivially_copy_pass_by_ref,
    reason = "the PNG writer for tests packs sizes and colors into bytes"
)]

use cabinet::sources::{Link, Scheme, YouTube};
use cabinet::{
    Action, Authorizer, CabinetServiceProvider, FolderPath, HasFolder, HasReferences, Kind, Placeable, Target,
};
use futures::future::BoxFuture;
use laravel::foundation::ApplicationBuilder;
use laravel::http::{Request, StatusCode};
use laravel::testing::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, cabinet::Variants)]
pub(crate) enum Variant {
    #[variant(cover(64, 64), format = Webp)]
    Thumb,
    #[variant(contain(200, 200), format = Jpeg, quality = 70)]
    Card,
    #[variant(width(400), name = "wide")]
    Large,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, cabinet::Folders)]
pub(crate) enum ContactFolder {
    #[folder("images", accepts = [Image], variants = [Variant::Thumb, Variant::Card])]
    Images,
    #[folder("documents", label = "Contracts & letters", accepts = [Pdf, Document, Text], max_megabytes = 1)]
    Documents,
    #[folder("videos", accepts = [Video], sources = [YouTube])]
    Videos,
    #[folder("avatar", accepts = [Image], single)]
    Avatar,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, cabinet::Folders)]
pub(crate) enum SharedFolder {
    Templates,
    #[folder("music", accepts = [Audio, Link])]
    Music,
}

/// A contact. The test app has two, without a table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Contact {
    pub id: i64,
    pub name: &'static str,
}

pub(crate) const ACME: Contact = Contact {
    id: 1,
    name: "Acme Corp",
};
pub(crate) const GLOBEX: Contact = Contact { id: 2, name: "Globex" };

impl HasFolder for Contact {
    type Folders = ContactFolder;
    const BASE: &'static str = "crm/contacts";

    fn folder_key(&self) -> String {
        self.id.to_string()
    }

    fn folder_label(&self) -> String {
        self.name.to_owned()
    }

    async fn find_for_folder(key: &str) -> laravel::Result<Option<Self>> {
        Ok([ACME, GLOBEX].into_iter().find(|contact| contact.id.to_string() == key))
    }

    async fn list_for_folder() -> laravel::Result<Vec<Self>> {
        Ok(vec![ACME, GLOBEX])
    }
}

/// A contract, placeable in folders.
#[derive(Debug, Clone)]
pub(crate) struct Contract {
    pub id: i64,
}

impl Placeable for Contract {
    const TYPE: &'static str = "contract";

    fn record_key(&self) -> String {
        self.id.to_string()
    }

    fn record_title(&self) -> String {
        format!("Contract #{}", self.id)
    }

    fn record_url(&self) -> Option<String> {
        Some(format!("/contracts/{}", self.id))
    }

    async fn find_record(key: &str) -> laravel::Result<Option<Self>> {
        Ok(key.parse().ok().filter(|id| *id < 100).map(|id| Self { id }))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, cabinet::References)]
pub(crate) enum ListingRef {
    #[reference("cover", one, accepts = [Image])]
    Cover,
    #[reference("gallery", accepts = [Image], max = 3)]
    Gallery,
    #[reference("contract", one, accepts = [Pdf], on_delete = Restrict)]
    Contract,
}

/// A listing with roles. Listings 1 to 49 exist.
#[derive(Debug, Clone)]
pub(crate) struct Listing {
    pub id: i64,
}

impl Placeable for Listing {
    const TYPE: &'static str = "listing";

    fn record_key(&self) -> String {
        self.id.to_string()
    }

    fn record_title(&self) -> String {
        format!("Listing #{}", self.id)
    }

    fn record_url(&self) -> Option<String> {
        Some(format!("/listings/{}", self.id))
    }

    async fn find_record(key: &str) -> laravel::Result<Option<Self>> {
        Ok(key.parse().ok().filter(|id| *id < 50).map(|id| Self { id }))
    }
}

impl HasReferences for Listing {
    type References = ListingRef;
}

/// Allows everything but the folder `secret` and what is in it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct TestAuthorizer;

impl Authorizer for TestAuthorizer {
    fn authorize<'a>(&'a self, _: &'a Request, action: Action, target: Target) -> BoxFuture<'a, laravel::Result<bool>> {
        Box::pin(async move {
            let _ = action;
            Ok(target.folder.segments().next() != Some("secret"))
        })
    }
}

pub(crate) fn spotify() -> Link {
    Link::new().scheme(Scheme::new("spotify").kind(Kind::Audio).embed(|uri| {
        let id = uri.rsplit([':', '/']).next()?;
        Some(format!("https://open.spotify.com/embed/track/{id}"))
    }))
}

pub(crate) fn provider() -> CabinetServiceProvider {
    let provider = CabinetServiceProvider::new()
        .variants::<Variant>()
        .model::<Contact>()
        .fixed::<SharedFolder>("shared")
        .source(YouTube)
        .source(spotify())
        .record::<Contract>()
        .references::<Listing>()
        .connector(Fake)
        .connector(FakePath)
        .authorize(TestAuthorizer);
    #[cfg(feature = "native")]
    let provider = provider.transformer(cabinet::transform::Native::new());
    provider
}

/// The test database. SQLite tests don't share a file: the framework's copies of a file can stay
/// locked for a moment after a test, and the next test that takes the copy fails.
fn database() -> String {
    std::env::var("CABINET_TEST_DATABASE").unwrap_or_else(|_| "sqlite::memory:".to_owned())
}

pub(crate) fn configure() -> ApplicationBuilder {
    configure_with(provider())
}

pub(crate) fn configure_with(provider: CabinetServiceProvider) -> ApplicationBuilder {
    configure_without_database(provider).refresh_database()
}

/// An app that borrows no test database, for tests of the boot checks. A boot that fails after it
/// borrowed one could leave that database locked for the next test.
pub(crate) fn configure_without_database(provider: CabinetServiceProvider) -> ApplicationBuilder {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_env("DATABASE_URL", database())
        .with_providers(move |providers| {
            providers.add(provider);
        })
        .with_routing(|routing, _| {
            routing.web(|route| {
                route.get("/_test/authorize", authorize);
            });
        })
}

/// Asks the app's authorizer, for the tests of `authorize_request` and its refusals.
async fn authorize(request: Request) -> laravel::Result<laravel::http::StatusCode> {
    cabinet::authorize_request(&request, Action::View, &FolderPath::root(), None).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub(crate) fn create() -> Application {
    configure().create()
}

/// An app with the keys of the OAuth connectors, for the connect tests.
pub(crate) fn create_oauth() -> Application {
    configure()
        .with_envs([
            ("CABINET_GRAPH_CLIENT_ID", "graph-client"),
            ("CABINET_GRAPH_CLIENT_SECRET", "graph-secret"),
            ("CABINET_DROPBOX_KEY", "dropbox-key"),
            ("CABINET_DROPBOX_SECRET", "dropbox-secret"),
        ])
        .create()
}

/// The MIME type of a file name, for the fake items.
fn file_mime(name: &str) -> Option<String> {
    let extension = name.rsplit_once('.')?.1.to_ascii_lowercase();
    Some(
        match extension.as_str() {
            "png" => "image/png",
            "jpg" | "jpeg" => "image/jpeg",
            "pdf" => "application/pdf",
            "txt" | "md" => "text/plain",
            _ => "application/octet-stream",
        }
        .to_owned(),
    )
}

/// A PNG of `width` × `height`.
pub(crate) fn png(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = Vec::new();
    let encoder = png_encoder::Encoder { width, height };
    encoder.write(&mut bytes);
    bytes
}

/// A minimal PNG writer for tests, so they don't need the `native` feature.
mod png_encoder {
    pub(crate) struct Encoder {
        pub(crate) width: u32,
        pub(crate) height: u32,
    }

    impl Encoder {
        pub(crate) fn write(&self, out: &mut Vec<u8>) {
            out.extend_from_slice(b"\x89PNG\r\n\x1a\n");
            let mut header = Vec::new();
            header.extend_from_slice(&self.width.to_be_bytes());
            header.extend_from_slice(&self.height.to_be_bytes());
            header.extend_from_slice(&[8, 2, 0, 0, 0]);
            chunk(out, b"IHDR", &header);
            let row = 1 + self.width as usize * 3;
            let mut raw = Vec::with_capacity(row * self.height as usize);
            for y in 0..self.height {
                raw.push(0);
                for x in 0..self.width {
                    raw.extend_from_slice(&[(x * 7) as u8, (y * 5) as u8, 120]);
                }
            }
            chunk(out, b"IDAT", &zlib_store(&raw));
            chunk(out, b"IEND", &[]);
        }
    }

    fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let mut crc_input = kind.to_vec();
        crc_input.extend_from_slice(data);
        out.extend_from_slice(kind);
        out.extend_from_slice(data);
        out.extend_from_slice(&crc32(&crc_input).to_be_bytes());
    }

    fn zlib_store(data: &[u8]) -> Vec<u8> {
        let mut out = vec![0x78, 0x01];
        let blocks: Vec<&[u8]> = data.chunks(65_535).collect();
        for (index, block) in blocks.iter().enumerate() {
            out.push(u8::from(index == blocks.len() - 1));
            let length = block.len() as u16;
            out.extend_from_slice(&length.to_le_bytes());
            out.extend_from_slice(&(!length).to_le_bytes());
            out.extend_from_slice(block);
        }
        let (mut a, mut b) = (1u32, 0u32);
        for byte in data {
            a = (a + u32::from(*byte)) % 65_521;
            b = (b + a) % 65_521;
        }
        out.extend_from_slice(&((b << 16) | a).to_be_bytes());
        out
    }

    fn crc32(data: &[u8]) -> u32 {
        let mut crc = 0xffff_ffffu32;
        for byte in data {
            crc ^= u32::from(*byte);
            for _ in 0..8 {
                crc = if crc & 1 == 1 {
                    (crc >> 1) ^ 0xedb8_8320
                } else {
                    crc >> 1
                };
            }
        }
        !crc
    }
}

pub(crate) const PDF: &[u8] = b"%PDF-1.4\n1 0 obj << >> endobj\ntrailer << >>\n%%EOF\n";

// ---- The fake connectors of the wave-2 tests -------------------------------------------------

use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, Mutex, PoisonError};

use cabinet::connectors::{Capabilities, Changes, Connect, Connector, Identity, RemoteItem, RemotePage};

/// What the fake connectors answer. Each test uses its own `test` key, in the connection's
/// config, so parallel tests don't see each other's items.
pub(crate) static FAKE: LazyLock<Mutex<FakeState>> = LazyLock::new(|| Mutex::new(FakeState::default()));

#[derive(Default)]
pub(crate) struct FakeState {
    pub items: HashMap<String, RemoteItem>,
    /// The children of a folder, by its ID. The root is `""`.
    pub children: HashMap<String, Vec<String>>,
    pub bytes: HashMap<String, Vec<u8>>,
    pub thumbnails: HashMap<String, Vec<u8>>,
    /// One queue per test key, for `changes`.
    pub changes: HashMap<String, Vec<Changes>>,
    pub cursors: HashMap<String, String>,
    pub unauthorize: HashSet<String>,
    /// The test keys whose `stat` is refused, while `changes` still works.
    pub stat_unauthorize: HashSet<String>,
    pub calls: HashMap<String, Vec<String>>,
}

impl FakeState {
    pub(crate) fn folder(&mut self, test: &str, id: &str, name: &str, parent: Option<&str>) {
        self.children
            .entry(key(test, parent.unwrap_or("")))
            .or_default()
            .push(id.to_owned());
        self.items.insert(
            key(test, id),
            RemoteItem {
                id: id.to_owned(),
                parent: parent.map(str::to_owned),
                name: name.to_owned(),
                folder: true,
                version: Some(format!("v1-{test}")),
                ..RemoteItem::default()
            },
        );
    }

    pub(crate) fn file(&mut self, test: &str, id: &str, name: &str, parent: Option<&str>, bytes: &[u8]) {
        self.children
            .entry(key(test, parent.unwrap_or("")))
            .or_default()
            .push(id.to_owned());
        self.items.insert(
            key(test, id),
            RemoteItem {
                id: id.to_owned(),
                parent: parent.map(str::to_owned),
                name: name.to_owned(),
                folder: false,
                kind: Kind::of_extension(name.rsplit_once('.').map_or("", |(_, extension)| extension)),
                mime: file_mime(name),
                size: Some(bytes.len() as u64),
                version: Some("v1".to_owned()),
                modified: Some("2026-12-10T09:00:00Z".to_owned()),
                web_url: Some(format!("https://fake.example/{id}")),
            },
        );
        self.bytes.insert(key(test, id), bytes.to_vec());
    }

    pub(crate) fn thumbnail(&mut self, test: &str, id: &str, bytes: &[u8]) {
        self.thumbnails.insert(key(test, id), bytes.to_vec());
    }

    /// The next version of an item, with new bytes.
    pub(crate) fn change(&mut self, test: &str, id: &str, version: &str, bytes: &[u8]) {
        if let Some(item) = self.items.get_mut(&key(test, id)) {
            item.version = Some(version.to_owned());
            item.size = Some(bytes.len() as u64);
        }
        self.bytes.insert(key(test, id), bytes.to_vec());
    }

    /// A change feed for the test key: the changed items, the deleted IDs, and the new cursor.
    pub(crate) fn push_changes(&mut self, test: &str, changes: Changes) {
        if let Some(cursor) = &changes.cursor {
            self.cursors.insert(test.to_owned(), cursor.clone());
        }
        self.changes.entry(test.to_owned()).or_default().push(changes);
    }

    pub(crate) fn remove(&mut self, test: &str, id: &str) {
        let parent = self
            .items
            .remove(&key(test, id))
            .and_then(|item| item.parent)
            .unwrap_or_default();
        if let Some(children) = self.children.get_mut(&key(test, &parent)) {
            children.retain(|child| child != id);
        }
    }

    pub(crate) fn unauthorize(&mut self, test: &str) {
        self.unauthorize.insert(test.to_owned());
    }

    pub(crate) fn unauthorize_stat(&mut self, test: &str) {
        self.stat_unauthorize.insert(test.to_owned());
    }

    pub(crate) fn record(&mut self, test: &str, call: String) {
        self.calls.entry(test.to_owned()).or_default().push(call);
    }

    pub(crate) fn clear_calls(&mut self, test: &str) {
        self.calls.remove(test);
    }

    pub(crate) fn calls(&self, test: &str) -> Vec<String> {
        self.calls.get(test).cloned().unwrap_or_default()
    }
}

fn test_key(connect: &Connect) -> String {
    connect.setting("test").unwrap_or_default()
}

/// The key of an item, folder, or byte array of one test.
fn key(test: &str, id: &str) -> String {
    format!("{test}:{id}")
}

/// A connector with IDs, changes, feeds, and thumbnails.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Fake;

/// A connector that names items by path and has no changes: the sync polls it with `stat`.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct FakePath;

impl Connector for Fake {
    const NAME: &'static str = "fake";
    const LABEL: &'static str = "Fake";

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            thumbnails: true,
            changes: true,
            feeds: true,
            search: true,
            oauth: false,
        }
    }

    fn feeds(&self) -> &'static [&'static str] {
        &["recent", "shared"]
    }

    fn list<'a>(
        &'a self,
        connect: &'a Connect,
        folder: Option<&'a str>,
        _: Option<&'a str>,
    ) -> BoxFuture<'a, cabinet::Result<RemotePage>> {
        Box::pin(async move {
            let mut state = FAKE.lock().unwrap_or_else(PoisonError::into_inner);
            if state.unauthorize.contains(&test_key(connect)) {
                return Err(cabinet::Error::Unauthorized(
                    "the fake account is disconnected".to_owned(),
                ));
            }
            let test = test_key(connect);
            state.record(&test, format!("list:{}", folder.unwrap_or("")));
            let items = fake_children(&state, &test, folder.unwrap_or(""));
            Ok(RemotePage { items, cursor: None })
        })
    }

    fn stat<'a>(&'a self, connect: &'a Connect, id: &'a str) -> BoxFuture<'a, cabinet::Result<Option<RemoteItem>>> {
        Box::pin(async move {
            let mut state = FAKE.lock().unwrap_or_else(PoisonError::into_inner);
            let test = test_key(connect);
            state.record(&test, format!("stat:{id}"));
            if state.unauthorize.contains(&test) || state.stat_unauthorize.contains(&test) {
                return Err(cabinet::Error::Unauthorized(
                    "the fake account is disconnected".to_owned(),
                ));
            }
            Ok(state.items.get(&key(&test, id)).cloned())
        })
    }

    fn read<'a>(&'a self, connect: &'a Connect, id: &'a str) -> BoxFuture<'a, cabinet::Result<Vec<u8>>> {
        Box::pin(async move {
            let mut state = FAKE.lock().unwrap_or_else(PoisonError::into_inner);
            let test = test_key(connect);
            state.record(&test, format!("read:{id}"));
            if state.unauthorize.contains(&test) {
                return Err(cabinet::Error::Unauthorized(
                    "the fake account is disconnected".to_owned(),
                ));
            }
            state
                .bytes
                .get(&key(&test, id))
                .cloned()
                .ok_or_else(|| cabinet::Error::Connector(format!("the fake has nothing at `{id}`")))
        })
    }

    fn thumbnail<'a>(
        &'a self,
        connect: &'a Connect,
        id: &'a str,
        _: Option<u32>,
    ) -> BoxFuture<'a, cabinet::Result<Option<Vec<u8>>>> {
        Box::pin(async move {
            let mut state = FAKE.lock().unwrap_or_else(PoisonError::into_inner);
            let test = test_key(connect);
            state.record(&test, format!("thumbnail:{id}"));
            Ok(state.thumbnails.get(&key(&test, id)).cloned())
        })
    }

    fn changes<'a>(
        &'a self,
        connect: &'a Connect,
        _: Option<&'a str>,
    ) -> BoxFuture<'a, cabinet::Result<Option<Changes>>> {
        Box::pin(async move {
            let mut state = FAKE.lock().unwrap_or_else(PoisonError::into_inner);
            let key = test_key(connect);
            state.record(&key, format!("changes:{key}"));
            if state.unauthorize.contains(&key) {
                return Err(cabinet::Error::Unauthorized(
                    "the fake account is disconnected".to_owned(),
                ));
            }
            let next = state
                .changes
                .get_mut(&key)
                .filter(|queue| !queue.is_empty())
                .map(|queue| queue.remove(0));
            Ok(Some(next.unwrap_or_else(|| Changes {
                cursor: state.cursors.get(&key).cloned(),
                ..Changes::default()
            })))
        })
    }

    fn feed<'a>(
        &'a self,
        connect: &'a Connect,
        name: &'a str,
        _: Option<&'a str>,
    ) -> BoxFuture<'a, cabinet::Result<Option<RemotePage>>> {
        Box::pin(async move {
            let mut state = FAKE.lock().unwrap_or_else(PoisonError::into_inner);
            let _ = name;
            let test = test_key(connect);
            state.record(&test, "feed".to_owned());
            let prefix = format!("{test}:");
            let items = state
                .items
                .iter()
                .filter(|(key, item)| key.starts_with(&prefix) && !item.folder)
                .map(|(_, item)| item.clone())
                .collect();
            Ok(Some(RemotePage { items, cursor: None }))
        })
    }

    fn search<'a>(
        &'a self,
        connect: &'a Connect,
        text: &'a str,
        _: Option<&'a str>,
    ) -> BoxFuture<'a, cabinet::Result<Option<RemotePage>>> {
        Box::pin(async move {
            let mut state = FAKE.lock().unwrap_or_else(PoisonError::into_inner);
            let namespace = test_key(connect);
            state.record(&namespace, format!("search:{text}"));
            let text = text.to_lowercase();
            let prefix = format!("{namespace}:");
            let items = state
                .items
                .iter()
                .filter(|(key, item)| {
                    key.starts_with(&prefix) && !item.folder && item.name.to_lowercase().contains(&text)
                })
                .map(|(_, item)| item.clone())
                .collect();
            Ok(Some(RemotePage { items, cursor: None }))
        })
    }
}

impl Connector for FakePath {
    const NAME: &'static str = "fake-path";
    const LABEL: &'static str = "Fake files";

    fn identity(&self) -> Identity {
        Identity::Path
    }

    fn list<'a>(
        &'a self,
        connect: &'a Connect,
        folder: Option<&'a str>,
        _: Option<&'a str>,
    ) -> BoxFuture<'a, cabinet::Result<RemotePage>> {
        Box::pin(async move {
            let mut state = FAKE.lock().unwrap_or_else(PoisonError::into_inner);
            let test = test_key(connect);
            state.record(&test, format!("list-path:{}", folder.unwrap_or("")));
            let items = fake_children(&state, &test, folder.unwrap_or(""));
            Ok(RemotePage { items, cursor: None })
        })
    }

    fn stat<'a>(&'a self, connect: &'a Connect, id: &'a str) -> BoxFuture<'a, cabinet::Result<Option<RemoteItem>>> {
        Box::pin(async move {
            let mut state = FAKE.lock().unwrap_or_else(PoisonError::into_inner);
            let test = test_key(connect);
            state.record(&test, format!("stat-path:{id}"));
            Ok(state.items.get(&key(&test, id)).cloned())
        })
    }

    fn read<'a>(&'a self, connect: &'a Connect, id: &'a str) -> BoxFuture<'a, cabinet::Result<Vec<u8>>> {
        Box::pin(async move {
            let mut state = FAKE.lock().unwrap_or_else(PoisonError::into_inner);
            let test = test_key(connect);
            state.record(&test, format!("read-path:{id}"));
            state
                .bytes
                .get(&key(&test, id))
                .cloned()
                .ok_or_else(|| cabinet::Error::Connector(format!("the fake has nothing at `{id}`")))
        })
    }
}

fn fake_children(state: &FakeState, test: &str, folder: &str) -> Vec<RemoteItem> {
    state
        .children
        .get(&key(test, folder))
        .into_iter()
        .flatten()
        .filter_map(|id| state.items.get(&key(test, id)).cloned())
        .collect()
}
