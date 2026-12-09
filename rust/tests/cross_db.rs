//! One SQLite database, written by one package and read by the other
//! (`spec/conformance/cross-db.sh`).
//!
//! The protocol, the same in both directions:
//! - `fill`: migrate, then a user folder `exchange` with `a.txt`, `b.txt`, `photo.png` and a link,
//!   a `test` connection at `connections/exchange` with the remote file `f1`, and `photo.png` in
//!   the `gallery` of contact 1.
//! - `change`: read what the other package wrote, then rename `b.txt` to `c.txt`, move `a.txt` to
//!   `contacts/1/documents`, rename the connection, set its policy to `keep`, copy the bytes of
//!   the remote file, add the folder `extra` with `from-second.txt`, and attach `photo.png` to
//!   `cover`.
//! - `verify`: the whole result of `change`.
//!
//! The disk is a directory next to the database, shared by both packages, so each one reads the
//! bytes that the other wrote. The app key is the one of the API fixtures.

mod common;
mod fixture;

use cabinet::tables::{ENTRIES, FOLDERS, table};
use cabinet::{
    Connection, Folder, FolderPath, HasReferencesExt, Kind, NewConnection, OnChange, OnRemoteDelete, SyncPolicy,
};
use laravel::testing::prelude::*;
use serde_json::Map;

use fixture::{ContactRef, acme};

const ALPHA: &[u8] = b"alpha";
const BETA: &[u8] = b"beta";
const GAMMA: &[u8] = b"gamma";

/// The fixture app on the database that `CABINET_TEST_DATABASE` names.
// The script runs these with `CABINET_TEST_DATABASE`; they need the other package's rows.
#[ignore = "run spec/conformance/cross-db.sh"]
#[laravel::test(app = fixture::open)]
async fn reads_and_changes_what_php_wrote(app: Application) -> laravel::Result<()> {
    let _queue = laravel::queue::fake();
    verify_fill().await?;
    change(&app).await?;
    saw("rust", "the change").await?;
    Ok(())
}

/// Migrates the database and fills it, for PHP to read and change.
// The script runs these with `CABINET_TEST_DATABASE`; they need the other package's rows.
#[ignore = "run spec/conformance/cross-db.sh"]
#[laravel::test(app = fixture::open)]
async fn writes_for_php(app: Application) -> laravel::Result<()> {
    let _queue = laravel::queue::fake();
    app.command("migrate:fresh --force").await.assert_successful();
    fill().await?;
    saw("rust", "the fill").await?;
    Ok(())
}

/// Reads what PHP changed.
// The script runs these with `CABINET_TEST_DATABASE`; they need the other package's rows.
#[ignore = "run spec/conformance/cross-db.sh"]
#[laravel::test(app = fixture::open)]
async fn verifies_what_php_changed(_app: Application) -> laravel::Result<()> {
    verify_change().await?;
    saw("rust", "the result").await?;
    Ok(())
}

async fn fill() -> laravel::Result<()> {
    Folder::root().create("exchange").await?;
    let exchange = FolderPath::parse("exchange")?;
    Folder::at(exchange.clone()).add_bytes("a.txt", ALPHA.to_vec()).await?;
    Folder::at(exchange.clone()).add_bytes("b.txt", BETA.to_vec()).await?;
    let photo = Folder::at(exchange.clone()).add_bytes("photo.png", pixel()).await?;
    Folder::at(exchange).add_url("https://example.com/report").await?;
    let connection = make_connection().await?;
    Folder::at(connection.mount.clone())
        .use_remote(&connection, "f1")
        .await?;
    acme().references(ContactRef::Gallery).attach(&photo).await?;
    Ok(())
}

/// Reads what the other package wrote, then changes and adds.
async fn change(app: &Application) -> laravel::Result<()> {
    verify_fill().await?;

    entry("exchange", "b.txt").await.rename("c.txt").await?;
    entry("exchange", "a.txt")
        .await
        .move_to(&FolderPath::parse("contacts/1/documents")?)
        .await?;

    let mut connection = connection().await;
    connection
        .update(
            Some("Exchange 2"),
            None,
            Some(SyncPolicy {
                on_change: OnChange::Keep,
                on_delete: OnRemoteDelete::Keep,
            }),
        )
        .await?;

    // Copies the bytes of the pending remote file, as the queue or `cabinet:sync` would.
    let remote = entry("connections/exchange", "front.png").await;
    app.job(cabinet::SyncRemoteEntry {
        entry_id: remote.id.clone(),
    })
    .await
    .assert_succeeded();

    Folder::root().create("extra").await?;
    Folder::at(FolderPath::parse("extra")?)
        .add_bytes("from-second.txt", GAMMA.to_vec())
        .await?;
    acme()
        .references(ContactRef::Cover)
        .attach(&entry("exchange", "photo.png").await)
        .await?;
    Ok(())
}

async fn verify_fill() -> laravel::Result<()> {
    let a = entry("exchange", "a.txt").await;
    assert_entry(&a, "disk", Kind::Text, Some("text/plain"));
    assert_bytes(&a, ALPHA).await?;
    let b = entry("exchange", "b.txt").await;
    assert_entry(&b, "disk", Kind::Text, Some("text/plain"));
    assert_bytes(&b, BETA).await?;
    let photo = entry("exchange", "photo.png").await;
    assert_entry(&photo, "disk", Kind::Image, Some("image/png"));
    assert_bytes(&photo, &pixel()).await?;
    let link = entry("exchange", "example.com∕report").await;
    assert_entry(&link, "link", Kind::Link, None);
    assert_eq!(
        link.url_original().await?,
        Some("https://example.com/report".to_owned())
    );

    let connection = connection().await;
    assert_eq!(connection.connector, "test");
    assert_eq!(connection.name, "Exchange");
    assert_eq!(connection.state.as_str(), "active");

    let remote = entry("connections/exchange", "front.png").await;
    assert_eq!(remote.source, "test");
    assert_eq!(remote.external_id.as_deref(), Some("f1"));
    assert_eq!(
        remote.remote.as_ref().and_then(|remote| remote.state.as_deref()),
        Some("pending")
    );
    assert_eq!(
        remote.remote.as_ref().map(|remote| remote.connection_id.as_str()),
        Some(connection.id.as_str())
    );

    let gallery = acme().references(ContactRef::Gallery).ids().await?;
    assert_eq!(gallery, vec![photo.id.clone()]);
    assert_eq!(table(ENTRIES).count().await?, 5);
    Ok(())
}

async fn verify_change() -> laravel::Result<()> {
    let photo = entry("exchange", "photo.png").await;

    let c = entry("exchange", "c.txt").await;
    assert_entry(&c, "disk", Kind::Text, Some("text/plain"));
    assert_bytes(&c, BETA).await?;
    let link = entry("exchange", "example.com∕report").await;
    assert_entry(&link, "link", Kind::Link, None);
    let a = entry("contacts/1/documents", "a.txt").await;
    assert_entry(&a, "disk", Kind::Text, Some("text/plain"));
    assert_bytes(&a, ALPHA).await?;
    let from_php = entry("extra", "from-second.txt").await;
    assert_entry(&from_php, "disk", Kind::Text, Some("text/plain"));
    assert_bytes(&from_php, GAMMA).await?;

    let remote = entry("connections/exchange", "front.png").await;
    assert_eq!(remote.source, "test");
    assert_eq!(remote.external_id.as_deref(), Some("f1"));
    assert_eq!(
        remote.remote.as_ref().and_then(|remote| remote.state.as_deref()),
        Some("ready")
    );
    assert_eq!(
        remote.remote.as_ref().and_then(|remote| remote.version.as_deref()),
        Some("v1")
    );
    assert_bytes(&remote, &pixel()).await?;

    let mut folders: Vec<String> = table(FOLDERS).pluck("path").await?;
    folders.sort();
    assert_eq!(
        folders,
        [
            "connections".to_owned(),
            "connections/exchange".to_owned(),
            "exchange".to_owned(),
            "extra".to_owned()
        ]
    );

    let connection = connection().await;
    assert_eq!(connection.name, "Exchange 2");
    assert_eq!(connection.policy.on_change, OnChange::Keep);
    assert_eq!(connection.policy.on_delete, OnRemoteDelete::Keep);
    assert_eq!(Connection::all().await?.len(), 1);

    let cover = acme().references(ContactRef::Cover).ids().await?;
    assert_eq!(cover, vec![photo.id.clone()]);
    assert_eq!(table(ENTRIES).count().await?, 6);
    Ok(())
}

/// The entry named `name` in `folder`.
async fn entry(folder: &str, name: &str) -> cabinet::Entry {
    Folder::at(FolderPath::parse(folder).expect("a valid fixture path"))
        .entries()
        .await
        .expect("the fixture folder to be readable")
        .into_iter()
        .find(|entry| entry.name == name)
        .unwrap_or_else(|| panic!("no entry `{name}` in `{folder}`"))
}

/// The one connection of the fixture, at the mount `connections/exchange`.
async fn connection() -> Connection {
    Connection::all()
        .await
        .expect("the connections to be readable")
        .into_iter()
        .find(|connection| connection.mount == FolderPath::parse("connections/exchange").expect("a valid fixture path"))
        .expect("the connection at `connections/exchange`")
}

async fn make_connection() -> cabinet::Result<Connection> {
    Connection::create(NewConnection {
        connector: "test".to_owned(),
        name: "Exchange".to_owned(),
        mount: "connections/exchange".to_owned(),
        owner: None,
        config: Map::new(),
        credentials: Map::new(),
        rules: None,
        policy: SyncPolicy::default(),
    })
    .await
}

fn assert_entry(entry: &cabinet::Entry, source: &str, kind: Kind, mime: Option<&str>) {
    assert_eq!(entry.source, source, "{}", entry.name);
    assert_eq!(entry.kind, kind, "{}", entry.name);
    assert_eq!(entry.mime(), mime, "{}", entry.name);
}

async fn assert_bytes(entry: &cabinet::Entry, expected: &[u8]) -> laravel::Result<()> {
    let file = entry
        .file
        .as_ref()
        .unwrap_or_else(|| panic!("{} has no file", entry.name));
    assert_eq!(
        file.disk()?.get(&file.path).await?,
        expected,
        "the bytes of {}",
        entry.name
    );
    Ok(())
}

fn pixel() -> Vec<u8> {
    hex::decode(fixture::PIXEL_HEX).expect("the fixture PNG is hex")
}

#[allow(clippy::print_stdout, reason = "the cross-db script prints what each side saw")]
async fn saw(side: &str, what: &str) -> laravel::Result<()> {
    println!(
        "{side} saw {what}: {} entries, {} folders, {} connections, {} references",
        table(ENTRIES).count().await?,
        table(FOLDERS).count().await?,
        table(cabinet::tables::CONNECTIONS).count().await?,
        table(cabinet::tables::REFERENCES).count().await?,
    );
    Ok(())
}
