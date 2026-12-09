//! The connections, their mounts, the remote entries, the sync, and the OAuth routes.
//!
//! No test calls a real provider: the fake connectors of [`common`] answer in memory. A test runs
//! inside a database transaction, so `.dispatch()` waits for a commit that never comes; the tests
//! run the job with `app.job(..)`, and `cabinet:sync` for the command path.
#![allow(clippy::too_many_lines, reason = "each test is one flow of the specification")]

mod common;

use cabinet::{Connection, Folder, HasReferencesExt};
use common::{FAKE, Listing, ListingRef, PDF, png};
use laravel::db::{col, values};
use laravel::http::client;
use laravel::storage;
use laravel::testing::prelude::*;
use serde_json::json;

/// Makes a connection of `connector` at `mount`, with the test key in its config.
async fn connect(app: &Application, connector: &str, test: &str, mount: &str) -> String {
    let response = app
        .post("/cabinet/connections")
        .json(json!({
            "connector": connector,
            "name": "Marketing",
            "mount": mount,
            "config": { "test": test },
            "credentials": {},
        }))
        .await;
    response.assert_created();
    response.json()["id"].as_str().unwrap().to_owned()
}

/// Runs the copy job of a remote entry, as a queue worker would.
async fn copy_job(app: &Application, entry: &cabinet::Entry) {
    app.job(cabinet::SyncRemoteEntry {
        entry_id: entry.id.clone(),
    })
    .await
    .assert_succeeded();
}

#[laravel::test(app = common::create)]
async fn lists_connectors_and_manages_connections(app: Application) -> laravel::Result<()> {
    storage::fake("local")?;
    let connectors = app.get("/cabinet/connectors").await;
    connectors.assert_ok();
    let body = connectors.json();
    let names: Vec<&str> = body
        .as_array()
        .unwrap()
        .iter()
        .map(|connector| connector["name"].as_str().unwrap())
        .collect();
    let mut expected = vec!["graph", "google", "dropbox", "fake"];
    if cfg!(feature = "filesystem") {
        expected.extend(["sftp", "ftp", "webdav", "s3"]);
    }
    for name in expected {
        assert!(names.contains(&name), "{names:?} has no {name}");
    }

    let id = connect(&app, "fake", "crud", "connections/marketing").await;
    let list = app.get("/cabinet/connections").await;
    list.assert_ok().assert_json(json!([{
        "id": id,
        "connector": "fake",
        "name": "Marketing",
        "mount": "connections/marketing",
        "state": "active",
        "error": null,
        "synced_at": null,
        "policy": { "on_change": "update", "on_delete": "keep" },
        "rules": null,
        "capabilities": ["thumbnails", "changes", "feeds", "search"],
    }]));
    assert!(list.json()[0].get("credentials").is_none());

    #[cfg(feature = "filesystem")]
    {
        let s3 = body
            .as_array()
            .unwrap()
            .iter()
            .find(|connector| connector["name"] == "s3")
            .cloned()
            .unwrap();
        assert_eq!(s3["oauth"], false);
        assert_eq!(s3["capabilities"], json!([]));
        assert_eq!(s3["config"][0]["name"], "bucket");
        assert_eq!(s3["config"][0]["required"], true);
        assert_eq!(s3["credentials"][1]["name"], "secret");
        assert_eq!(s3["credentials"][1]["type"], "password");
        app.post("/cabinet/connections")
            .json(json!({
                "connector": "s3",
                "name": "Files",
                "mount": "connections/s3",
                "config": { "region": "eu-central-1" },
                "credentials": { "key": "AKIA", "secret": "shh" },
            }))
            .await
            .assert_unprocessable()
            .assert_json_fragment(json!({ "errors": { "config.bucket": ["Bucket is required"] } }));
    }

    app.patch(format!("/cabinet/connections/{id}"))
        .json(json!({ "name": "Growth", "policy": { "on_change": "keep", "on_delete": "detach" } }))
        .await
        .assert_ok()
        .assert_json_path("name", "Growth")
        .assert_json_path("policy.on_change", "keep")
        .assert_json_path("policy.on_delete", "detach");

    // Credentials are encrypted with the format of section 9.8 and never come back in JSON.
    let secretive = app
        .post("/cabinet/connections")
        .json(json!({
            "connector": "fake",
            "name": "Secretive",
            "mount": "connections/secretive",
            "config": { "test": "crud" },
            "credentials": { "key": "AKIA", "secret": "shh" },
        }))
        .await
        .assert_created()
        .json()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let stored: String = cabinet::tables::table(cabinet::tables::CONNECTIONS)
        .filter(col("id").eq(secretive.as_str()))
        .value("credentials")
        .await?
        .unwrap();
    assert!(stored.starts_with("cabinet1:"), "{stored}");
    let connection = Connection::find_or_fail(&secretive).await?;
    assert_eq!(connection.credentials.unwrap()["secret"], "shh");

    app.delete(format!("/cabinet/connections/{id}"))
        .json(json!({ "delete_entries": false }))
        .await
        .assert_no_content();
    app.get("/cabinet/connections").await.assert_json_count(1);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn browses_a_mount_and_uses_a_remote_file(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("local")?;
    let photo = png(10, 10);
    let brief = PDF.to_vec();
    {
        let mut state = FAKE.lock().unwrap();
        state.file("mount", "f1", "front.jpg", None, &photo);
        state.folder("mount", "d1", "Campaigns", None);
        state.file("mount", "f2", "brief.pdf", Some("d1"), &brief);
        state.thumbnail("mount", "f1", b"THUMB");
    }
    let id = connect(&app, "fake", "mount", "connections/marketing").await;

    // The parent folder shows the mount.
    let parent = app.get("/cabinet/folders?path=connections").await;
    parent.assert_ok().assert_json_path("folders.0.kind", "mount");
    assert_eq!(parent.json()["folders"][0]["label"], "Marketing");

    // The mount root: a remote folder, a remote file, and the feeds of the connector.
    let root = app.get("/cabinet/folders?path=connections/marketing").await;
    root.assert_ok()
        .assert_json_path("folder.kind", "mount")
        .assert_json_path("folder.label", "Marketing");
    let body = root.json();
    assert_eq!(body["rules"]["accepts"], json!([]));
    let folders: Vec<&str> = body["folders"]
        .as_array()
        .unwrap()
        .iter()
        .map(|folder| folder["name"].as_str().unwrap())
        .collect();
    assert!(folders.contains(&"Campaigns"), "{folders:?}");
    assert!(
        folders.contains(&"@recent") && folders.contains(&"@shared"),
        "{folders:?}"
    );
    let remote = body["remote"].as_array().unwrap();
    assert_eq!(remote.len(), 1);
    assert_eq!(remote[0]["id"], "f1");
    assert_eq!(remote[0]["connection"], id);
    assert_eq!(remote[0]["entry_id"], json!(null));
    assert_eq!(
        remote[0]["thumbnail_url"],
        format!("/cabinet/connections/{id}/thumbnails/f1")
    );
    assert_eq!(remote[0]["web_url"], "https://fake.example/f1");

    // A listing is cached for 60 seconds per connection and folder.
    FAKE.lock().unwrap().clear_calls("mount");
    app.get("/cabinet/folders?path=connections/marketing").await.assert_ok();
    assert!(
        FAKE.lock().unwrap().calls("mount").is_empty(),
        "the page was listed again"
    );

    // A path below the mount is the chain of folder names: the fake has IDs, so cabinet resolves
    // the folder's ID and caches it.
    let inner = app.get("/cabinet/folders?path=connections/marketing/Campaigns").await;
    inner.assert_ok().assert_json_path("folder.kind", "mount");
    assert_eq!(inner.json()["remote"][0]["id"], "f2");
    assert!(FAKE.lock().unwrap().calls("mount").contains(&"list:d1".to_owned()));

    // A feed lists the connector's items.
    let feed = app.get("/cabinet/folders?path=connections/marketing/@recent").await;
    feed.assert_ok().assert_json_path("folder.kind", "feed");
    assert_eq!(feed.json()["remote"].as_array().unwrap().len(), 2);

    // Using a remote file makes an entry; the queued job copies its bytes.
    let connection = Connection::find_or_fail(&id).await?;
    let entry = Folder::at(connection.mount.clone())
        .use_remote(&connection, "f1")
        .await?;
    assert_eq!(entry.name, "front.jpg");
    assert_eq!(entry.remote.as_ref().unwrap().state.as_deref(), Some("pending"));
    copy_job(&app, &entry).await;
    let entry = cabinet::Entry::find_or_fail(&entry.id).await?;
    assert_eq!(entry.remote.as_ref().unwrap().state.as_deref(), Some("ready"));
    let file = entry.file.clone().unwrap();
    assert_eq!(disk.get(&file.path).await?, photo);
    assert_eq!(entry.metadata["info"]["url"], "https://fake.example/f1");
    assert_eq!(
        entry.metadata["info"]["thumbnail"],
        format!("/cabinet/connections/{id}/thumbnails/f1")
    );

    let root = app.get("/cabinet/folders?path=connections/marketing").await;
    assert_eq!(root.json()["remote"][0]["entry_id"], entry.id);
    assert_eq!(
        root.json()["entries"][0]["id"],
        entry.id,
        "entries of the mount are in the listing"
    );
    assert_eq!(root.json()["entries"][0]["sync"]["state"], "ready");

    // Using the same item again gives the same entry.
    let again = app
        .post("/cabinet/remote-entries")
        .json(json!({ "connection": id, "item": "f1", "folder": "connections/marketing" }))
        .await;
    again.assert_created().assert_json_path("entry.id", entry.id.clone());
    assert_eq!(Connection::find_or_fail(&id).await?.entries().await?.len(), 1);

    // The thumbnail comes through the route, cached for a day.
    let thumbnail = app.get(format!("/cabinet/connections/{id}/thumbnails/f1")).await;
    thumbnail
        .assert_ok()
        .assert_header("content-type", "image/jpeg")
        .assert_header("cache-control", "public, max-age=86400");
    assert_eq!(thumbnail.text(), "THUMB");
    FAKE.lock().unwrap().clear_calls("mount");
    app.get(format!("/cabinet/connections/{id}/thumbnails/f1"))
        .await
        .assert_ok();
    assert!(
        FAKE.lock().unwrap().calls("mount").is_empty(),
        "the thumbnail was read again"
    );

    // Copying a remote file into cabinet makes a local entry that keeps its bytes.
    let brief = Folder::at(connection.mount.clone())
        .use_remote(&connection, "f2")
        .await?;
    copy_job(&app, &brief).await;
    let copied = app
        .post("/cabinet/actions/copy-to-cabinet")
        .json(json!({
            "entries": [brief.id],
            "input": { "folder": "crm/contacts/1/documents" },
        }))
        .await;
    copied
        .assert_ok()
        .assert_json_path("refresh", true)
        .assert_json_count_at("entries", 1)
        .assert_json_path("entries.0.source", "disk")
        .assert_json_path("entries.0.sync", json!(null));
    let copy = cabinet::Entry::find_or_fail(copied.json()["entries"][0]["id"].as_str().unwrap()).await?;
    assert_eq!(disk.get(&copy.file.unwrap().path).await?, PDF);

    // Detaching the remote entry keeps its bytes and makes it local.
    let detached = app
        .post("/cabinet/actions/detach")
        .json(json!({ "entries": [brief.id] }))
        .await;
    detached.assert_ok().assert_json_path("refresh", true);
    let brief = cabinet::Entry::find_or_fail(&brief.id).await?;
    assert!(brief.remote.is_none());
    assert_eq!(brief.source, "disk");
    assert!(brief.external_id.is_none());
    Ok(())
}

#[laravel::test(app = common::create)]
async fn the_sync_updates_changed_files_and_keeps_them_when_asked(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("local")?;
    let first = png(10, 10);
    let second = png(20, 20);
    {
        let mut state = FAKE.lock().unwrap();
        state.file("sync", "f1", "front.jpg", None, &first);
    }
    let id = connect(&app, "fake", "sync", "connections/marketing").await;
    let connection = Connection::find_or_fail(&id).await?;
    let entry = Folder::at(connection.mount.clone())
        .use_remote(&connection, "f1")
        .await?;
    copy_job(&app, &entry).await;

    // The change feed has a new version of the item.
    {
        let mut state = FAKE.lock().unwrap();
        state.change("sync", "f1", "v2", &second);
        let changed = state.items["sync:f1"].clone();
        state.push_changes(
            "sync",
            cabinet::Changes {
                changed: vec![changed],
                cursor: Some("c1".to_owned()),
                ..cabinet::Changes::default()
            },
        );
    }
    app.command("cabinet:sync").await.assert_successful();
    let updated = cabinet::Entry::find_or_fail(&entry.id).await?;
    assert_eq!(updated.remote.as_ref().unwrap().version.as_deref(), Some("v2"));
    assert_eq!(disk.get(&updated.file.as_ref().unwrap().path).await?, second);
    assert_eq!(Connection::find_or_fail(&id).await?.cursor.as_deref(), Some("c1"));

    // `on_change` `keep` leaves the copy alone.
    app.patch(format!("/cabinet/connections/{id}"))
        .json(json!({ "policy": { "on_change": "keep", "on_delete": "keep" } }))
        .await
        .assert_ok();
    {
        let mut state = FAKE.lock().unwrap();
        state.change("sync", "f1", "v3", &first);
        let changed = state.items["sync:f1"].clone();
        state.push_changes(
            "sync",
            cabinet::Changes {
                changed: vec![changed],
                cursor: Some("c2".to_owned()),
                ..cabinet::Changes::default()
            },
        );
    }
    app.command("cabinet:sync").await.assert_successful();
    let kept = cabinet::Entry::find_or_fail(&entry.id).await?;
    assert_eq!(kept.remote.as_ref().unwrap().version.as_deref(), Some("v2"));
    assert_eq!(disk.get(&kept.file.as_ref().unwrap().path).await?, second);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn the_sync_applies_the_delete_policy(app: Application) -> laravel::Result<()> {
    storage::fake("local")?;
    {
        let mut state = FAKE.lock().unwrap();
        state.file("delete", "delete.pdf", "delete.pdf", None, PDF);
        state.file("delete", "restrict.pdf", "restrict.pdf", None, PDF);
    }
    let id = connect(&app, "fake", "delete", "connections/marketing").await;
    let connection = Connection::find_or_fail(&id).await?;
    let mount = Folder::at(connection.mount.clone());
    let delete = mount.use_remote(&connection, "delete.pdf").await?;
    let restrict = mount.use_remote(&connection, "restrict.pdf").await?;
    copy_job(&app, &delete).await;
    copy_job(&app, &restrict).await;
    Listing { id: 7 }
        .references(ListingRef::Contract)
        .attach(&restrict)
        .await?;

    // `delete` removes the entry, except when a `restrict` reference holds it: then it is
    // `missing`.
    app.patch(format!("/cabinet/connections/{id}"))
        .json(json!({ "policy": { "on_change": "update", "on_delete": "delete" } }))
        .await
        .assert_ok();
    {
        let mut state = FAKE.lock().unwrap();
        state.remove("delete", "delete.pdf");
        state.remove("delete", "restrict.pdf");
        state.push_changes(
            "delete",
            cabinet::Changes {
                deleted: vec!["delete.pdf".to_owned(), "restrict.pdf".to_owned()],
                cursor: Some("c1".to_owned()),
                ..cabinet::Changes::default()
            },
        );
    }
    app.command("cabinet:sync").await.assert_successful();

    assert!(cabinet::Entry::find(&delete.id).await?.is_none());
    let restrict = cabinet::Entry::find_or_fail(&restrict.id).await?;
    assert_eq!(restrict.remote.as_ref().unwrap().state.as_deref(), Some("missing"));
    Ok(())
}

#[laravel::test(app = common::create)]
async fn the_delete_policy_can_keep_or_detach(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("local")?;
    {
        let mut state = FAKE.lock().unwrap();
        state.file("policy", "keep.pdf", "keep.pdf", None, PDF);
        state.file("policy", "detach.pdf", "detach.pdf", None, PDF);
    }
    let id = connect(&app, "fake", "policy", "connections/marketing").await;
    let connection = Connection::find_or_fail(&id).await?;
    let mount = Folder::at(connection.mount.clone());
    let keep = mount.use_remote(&connection, "keep.pdf").await?;
    let detach = mount.use_remote(&connection, "detach.pdf").await?;
    copy_job(&app, &keep).await;
    copy_job(&app, &detach).await;
    let file = cabinet::Entry::find_or_fail(&keep.id).await?.file.unwrap();

    {
        let mut state = FAKE.lock().unwrap();
        state.remove("policy", "keep.pdf");
        state.remove("policy", "detach.pdf");
        state.push_changes(
            "policy",
            cabinet::Changes {
                deleted: vec!["keep.pdf".to_owned(), "detach.pdf".to_owned()],
                cursor: Some("c1".to_owned()),
                ..cabinet::Changes::default()
            },
        );
    }
    app.patch(format!("/cabinet/connections/{id}"))
        .json(json!({ "policy": { "on_change": "update", "on_delete": "keep" } }))
        .await
        .assert_ok();
    app.command("cabinet:sync").await.assert_successful();
    let kept = cabinet::Entry::find_or_fail(&keep.id).await?;
    assert_eq!(kept.remote.as_ref().unwrap().state.as_deref(), Some("missing"));
    assert_eq!(disk.get(&file.path).await?, PDF, "the copy stays");

    {
        let mut state = FAKE.lock().unwrap();
        state.push_changes(
            "policy",
            cabinet::Changes {
                deleted: vec!["detach.pdf".to_owned()],
                cursor: Some("c2".to_owned()),
                ..cabinet::Changes::default()
            },
        );
    }
    app.patch(format!("/cabinet/connections/{id}"))
        .json(json!({ "policy": { "on_change": "update", "on_delete": "detach" } }))
        .await
        .assert_ok();
    app.command("cabinet:sync").await.assert_successful();
    let detached = cabinet::Entry::find_or_fail(&detach.id).await?;
    assert!(detached.remote.is_none(), "detached entries are local");
    assert_eq!(detached.source, "disk");
    assert_eq!(disk.get(&detached.file.unwrap().path).await?, PDF);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn the_sync_polls_file_systems_with_stat(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("local")?;
    {
        let mut state = FAKE.lock().unwrap();
        state.file("poll", "notes.txt", "notes.txt", None, b"one");
    }
    let id = connect(&app, "fake-path", "poll", "connections/files").await;
    let connection = Connection::find_or_fail(&id).await?;
    let entry = Folder::at(connection.mount.clone())
        .use_remote(&connection, "notes.txt")
        .await?;
    app.command("cabinet:sync").await.assert_successful();
    let copied = cabinet::Entry::find_or_fail(&entry.id).await?;
    assert_eq!(copied.remote.as_ref().unwrap().state.as_deref(), Some("ready"));
    assert_eq!(disk.get(&copied.file.as_ref().unwrap().path).await?, b"one".to_vec());

    // A different version is a change; the connector has no `changes`, so the sync stats it.
    FAKE.lock().unwrap().change("poll", "notes.txt", "v2", b"two");
    app.command("cabinet:sync").await.assert_successful();
    let updated = cabinet::Entry::find_or_fail(&entry.id).await?;
    assert_eq!(updated.remote.as_ref().unwrap().version.as_deref(), Some("v2"));
    assert_eq!(disk.get(&updated.file.as_ref().unwrap().path).await?, b"two".to_vec());

    // No item is a deletion.
    FAKE.lock().unwrap().remove("poll", "notes.txt");
    app.command("cabinet:sync").await.assert_successful();
    let missing = cabinet::Entry::find_or_fail(&entry.id).await?;
    assert_eq!(missing.remote.as_ref().unwrap().state.as_deref(), Some("missing"));
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_connection_that_fails_authentication_keeps_its_copies(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("local")?;
    {
        let mut state = FAKE.lock().unwrap();
        state.file("auth", "front.jpg", "front.jpg", None, &png(8, 8));
    }
    let id = connect(&app, "fake", "auth", "connections/marketing").await;
    let connection = Connection::find_or_fail(&id).await?;
    let entry = Folder::at(connection.mount.clone())
        .use_remote(&connection, "front.jpg")
        .await?;
    copy_job(&app, &entry).await;
    let file = cabinet::Entry::find_or_fail(&entry.id).await?.file.unwrap();

    FAKE.lock().unwrap().unauthorize("auth");
    app.command("cabinet:sync").await.assert_successful();
    let connection = Connection::find_or_fail(&id).await?;
    assert_eq!(connection.state, cabinet::ConnectionState::Failed);
    assert!(connection.error.is_some());
    let entry = cabinet::Entry::find_or_fail(&entry.id).await?;
    assert_eq!(entry.remote.as_ref().unwrap().state.as_deref(), Some("ready"));
    assert_eq!(disk.get(&file.path).await?, png(8, 8), "the copy stays");
    app.get("/cabinet/connections")
        .await
        .assert_json_path("0.state", "failed");
    Ok(())
}

#[laravel::test(app = common::create)]
async fn the_sync_marks_a_connection_failed_when_a_copy_is_unauthorized(app: Application) -> laravel::Result<()> {
    storage::fake("local")?;
    {
        let mut state = FAKE.lock().unwrap();
        state.file("copy-unauth", "pending.pdf", "pending.pdf", None, PDF);
        state.file("copy-unauth", "gone.pdf", "gone.pdf", None, PDF);
    }
    let id = connect(&app, "fake", "copy-unauth", "connections/marketing").await;
    let connection = Connection::find_or_fail(&id).await?;
    let pending = Folder::at(connection.mount.clone())
        .use_remote(&connection, "pending.pdf")
        .await?;
    let gone = Folder::at(connection.mount.clone())
        .use_remote(&connection, "gone.pdf")
        .await?;
    // The changes feed still works, so the connection is active when the copies run.
    FAKE.lock().unwrap().unauthorize_stat("copy-unauth");
    for entry in [&pending, &gone] {
        cabinet::tables::table(cabinet::tables::ENTRIES)
            .filter(col("id").eq(entry.id.as_str()))
            .update(values! { sync_state: "pending" })
            .await?;
    }
    app.command("cabinet:sync").await.assert_successful();
    let entry = cabinet::Entry::find_or_fail(&pending.id).await?;
    assert_eq!(entry.remote.as_ref().unwrap().state.as_deref(), Some("failed"));
    assert_eq!(
        Connection::find_or_fail(&id).await?.state,
        cabinet::ConnectionState::Failed
    );

    // A copy whose item is gone is not a failure.
    {
        let mut state = FAKE.lock().unwrap();
        state.stat_unauthorize.clear();
        state.remove("copy-unauth", "gone.pdf");
    }
    cabinet::tables::table(cabinet::tables::ENTRIES)
        .filter(col("id").eq(gone.id.as_str()))
        .update(values! { sync_state: "pending" })
        .await?;
    cabinet::tables::table(cabinet::tables::CONNECTIONS)
        .filter(col("id").eq(id.as_str()))
        .update(values! { state: "active" })
        .await?;
    app.command("cabinet:sync").await.assert_successful();
    Ok(())
}

#[laravel::test(app = common::create)]
async fn removes_a_connection_and_detaches_or_deletes_its_entries(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("local")?;
    {
        let mut state = FAKE.lock().unwrap();
        state.file("detach-on-delete", "one.pdf", "one.pdf", None, PDF);
        state.file("delete-on-delete", "two.pdf", "two.pdf", None, PDF);
    }
    let id = connect(&app, "fake", "detach-on-delete", "connections/marketing").await;
    let connection = Connection::find_or_fail(&id).await?;
    let one = Folder::at(connection.mount.clone())
        .use_remote(&connection, "one.pdf")
        .await?;
    copy_job(&app, &one).await;
    let one_file = cabinet::Entry::find_or_fail(&one.id).await?.file.unwrap();

    app.delete(format!("/cabinet/connections/{id}"))
        .json(json!({ "delete_entries": false }))
        .await
        .assert_no_content();
    let one = cabinet::Entry::find_or_fail(&one.id).await?;
    assert!(one.remote.is_none());
    assert_eq!(one.source, "disk");
    assert!(
        disk.get(&one_file.path).await.is_ok(),
        "the detached entry keeps its bytes"
    );

    // A connection that is deleted with its entries removes them.
    let id = connect(&app, "fake", "delete-on-delete", "connections/files").await;
    let connection = Connection::find_or_fail(&id).await?;
    let two = Folder::at(connection.mount.clone())
        .use_remote(&connection, "two.pdf")
        .await?;
    copy_job(&app, &two).await;
    let two_file = cabinet::Entry::find_or_fail(&two.id).await?.file.unwrap();
    app.delete(format!("/cabinet/connections/{id}"))
        .json(json!({ "delete_entries": true }))
        .await
        .assert_no_content();
    assert!(cabinet::Entry::find(&two.id).await?.is_none());
    assert!(disk.get(&two_file.path).await.is_err(), "the bytes are gone");
    Ok(())
}

#[laravel::test(app = common::create_oauth)]
async fn connects_an_account_through_oauth(app: Application) -> laravel::Result<()> {
    let http = client::fake().with(
        "login.microsoftonline.com/*",
        json!({ "access_token": "access-1", "refresh_token": "refresh-1", "expires_in": 3600 }),
    );

    let connect = app
        .get("/cabinet/connections/connect/graph?name=Marketing&mount=connections/marketing")
        .await;
    connect.assert_redirect();
    let location = connect.header("location").unwrap().to_owned();
    assert!(
        location.starts_with("https://login.microsoftonline.com/common/oauth2/v2.0/authorize"),
        "{location}"
    );
    assert!(location.contains("scope=offline_access"), "{location}");
    let state = location
        .split("state=")
        .nth(1)
        .unwrap_or_default()
        .split('&')
        .next()
        .unwrap_or_default()
        .to_owned();
    assert_ne!(state, "");

    app.get(format!(
        "/cabinet/connections/callback/graph?code=the-code&state={state}"
    ))
    .await
    .assert_redirect_to("/");

    let connections = app.get("/cabinet/connections").await;
    connections.assert_ok().assert_json_path("0.connector", "graph");
    connections.assert_json_missing_path("0.credentials");
    let id = connections.json()[0]["id"].as_str().unwrap().to_owned();
    let stored: String = cabinet::tables::table(cabinet::tables::CONNECTIONS)
        .filter(col("id").eq(id.as_str()))
        .value("credentials")
        .await?
        .unwrap();
    assert!(stored.starts_with("cabinet1:"));
    let connection = Connection::find_or_fail(&id).await?;
    assert_eq!(connection.credentials.unwrap()["refresh_token"], "refresh-1");
    http.assert_sent(|request| request.url().contains("oauth2/v2.0/token"));

    // A state that was changed doesn't work.
    app.get("/cabinet/connections/callback/graph?code=the-code&state=bogus")
        .await
        .assert_forbidden();
    app.get("/cabinet/connections/connect/nope?name=x&mount=connections/x")
        .await
        .assert_unprocessable();
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_mount_accepts_entries_only_of_the_connector(app: Application) -> laravel::Result<()> {
    storage::fake("local")?;
    {
        let mut state = FAKE.lock().unwrap();
        state.file("rules", "front.jpg", "front.jpg", None, &png(10, 10));
    }
    let id = app
        .post("/cabinet/connections")
        .json(json!({
            "connector": "fake",
            "name": "Photos",
            "mount": "connections/photos",
            "config": { "test": "rules" },
            "rules": { "accepts": ["pdf"] },
        }))
        .await
        .assert_created()
        .json()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    app.post("/cabinet/remote-entries")
        .json(json!({ "connection": id, "item": "front.jpg" }))
        .await
        .assert_unprocessable()
        .assert_json_path("message", "this folder accepts pdf, not image");
    Ok(())
}

#[laravel::test(app = common::create)]
async fn the_authorizer_sees_connections(app: Application) -> laravel::Result<()> {
    storage::fake("local")?;
    {
        let mut state = FAKE.lock().unwrap();
        state.file("authz", "front.jpg", "front.jpg", None, &png(4, 4));
    }
    let id = Connection::create(cabinet::NewConnection {
        connector: "fake".to_owned(),
        name: "Secret".to_owned(),
        mount: "secret/marketing".to_owned(),
        owner: None,
        config: json!({ "test": "authz" }).as_object().cloned().unwrap_or_default(),
        credentials: serde_json::Map::new(),
        rules: None,
        policy: cabinet::SyncPolicy::default(),
    })
    .await?
    .id;
    app.get("/cabinet/folders?path=secret/marketing")
        .await
        .assert_forbidden();
    app.delete(format!("/cabinet/connections/{id}"))
        .json(json!({ "delete_entries": false }))
        .await
        .assert_forbidden();
    app.post(format!("/cabinet/connections/{id}/sync"))
        .await
        .assert_forbidden();
    Ok(())
}

#[laravel::test(app = common::create)]
async fn detaching_a_pending_entry_copies_its_bytes_first(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("local")?;
    {
        let mut state = FAKE.lock().unwrap();
        state.file("detach-pending", "pending.pdf", "pending.pdf", None, PDF);
    }
    let id = connect(&app, "fake", "detach-pending", "connections/marketing").await;
    let connection = Connection::find_or_fail(&id).await?;
    let entry = Folder::at(connection.mount.clone())
        .use_remote(&connection, "pending.pdf")
        .await?;
    assert_eq!(entry.remote.as_ref().unwrap().state.as_deref(), Some("pending"));
    assert!(entry.file.is_none());

    // Detaching waits for the copy, so the local entry has a file.
    app.post("/cabinet/actions/detach")
        .json(json!({ "entries": [entry.id] }))
        .await
        .assert_ok();
    let detached = cabinet::Entry::find_or_fail(&entry.id).await?;
    assert!(detached.remote.is_none());
    assert_eq!(detached.source, "disk");
    let file = detached.file.unwrap();
    assert_eq!(disk.get(&file.path).await?, PDF);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_copy_error_marks_the_entry_not_the_connection(app: Application) -> laravel::Result<()> {
    storage::fake("local")?;
    {
        let mut state = FAKE.lock().unwrap();
        state.file("copy-error", "front.jpg", "front.jpg", None, &png(6, 6));
    }
    let id = connect(&app, "fake", "copy-error", "connections/marketing").await;
    let connection = Connection::find_or_fail(&id).await?;
    let entry = Folder::at(connection.mount.clone())
        .use_remote(&connection, "front.jpg")
        .await?;
    copy_job(&app, &entry).await;

    // The item still exists, but its bytes can't be read: the entry records the failure, and the
    // connection stays active.
    {
        let mut state = FAKE.lock().unwrap();
        state.change("copy-error", "front.jpg", "v2", b"");
        state.bytes.remove("copy-error:front.jpg");
        let changed = state.items["copy-error:front.jpg"].clone();
        state.push_changes(
            "copy-error",
            cabinet::Changes {
                changed: vec![changed],
                cursor: Some("c1".to_owned()),
                ..cabinet::Changes::default()
            },
        );
    }
    app.command("cabinet:sync").await.assert_successful();
    let entry = cabinet::Entry::find_or_fail(&entry.id).await?;
    assert_eq!(entry.remote.as_ref().unwrap().state.as_deref(), Some("failed"));
    assert!(entry.data().await?.sync.unwrap().error.is_some());
    let connection = Connection::find_or_fail(&id).await?;
    assert_eq!(connection.state, cabinet::ConnectionState::Active);
    assert!(connection.error.is_none());
    Ok(())
}

#[laravel::test(app = common::create)]
async fn google_exports_native_files_as_pdf(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("local")?;
    let http = client::fake()
        .with(
            "*drive/v3/files/1Doc/export*",
            client::response()
                .header("content-type", "application/pdf")
                .body(PDF.to_vec()),
        )
        .with(
            "*drive/v3/files/1Doc?fields=mimeType*",
            json!({ "mimeType": "application/vnd.google-apps.document" }),
        )
        .with(
            "*drive/v3/files/1Doc*",
            json!({
                "id": "1Doc",
                "name": "Notes",
                "mimeType": "application/vnd.google-apps.document",
                "version": "1",
                "modifiedTime": "2026-12-10T09:00:00.000Z"
            }),
        );
    let connection = Connection::create(cabinet::NewConnection {
        connector: "google".to_owned(),
        name: "Drive".to_owned(),
        mount: "connections/drive".to_owned(),
        owner: None,
        config: serde_json::Map::new(),
        credentials: json!({ "access_token": "token", "expires_at": 4_000_000_000u64 })
            .as_object()
            .cloned()
            .unwrap_or_default(),
        rules: None,
        policy: cabinet::SyncPolicy::default(),
    })
    .await?;
    let entry = Folder::at(connection.mount.clone())
        .use_remote(&connection, "1Doc")
        .await?;
    copy_job(&app, &entry).await;
    let entry = cabinet::Entry::find_or_fail(&entry.id).await?;
    assert_eq!(entry.remote.as_ref().unwrap().state.as_deref(), Some("ready"));
    assert_eq!(entry.kind, cabinet::Kind::Pdf);
    assert_eq!(entry.mime(), Some("application/pdf"));
    let file = entry.file.unwrap();
    assert_eq!(disk.get(&file.path).await?, PDF);
    http.assert_sent(|request| request.url().contains("/export"));
    Ok(())
}

#[laravel::test(app = common::create_oauth)]
async fn the_oauth_routes_refuse_bad_requests(app: Application) -> laravel::Result<()> {
    // A connector that doesn't connect through OAuth.
    app.get("/cabinet/connections/connect/fake?mount=connections/fake")
        .await
        .assert_unprocessable();
    // A connect without a mount.
    app.get("/cabinet/connections/connect/graph")
        .await
        .assert_unprocessable();
    // The provider refused.
    app.get("/cabinet/connections/callback/graph?error=access_denied&error_description=nope")
        .await
        .assert_unprocessable();
    // A callback without a state.
    app.get("/cabinet/connections/callback/graph?code=x")
        .await
        .assert_unprocessable();

    let connect = app
        .get("/cabinet/connections/connect/graph?mount=connections/graph")
        .await;
    connect.assert_redirect();
    let location = connect.header("location").unwrap().to_owned();
    let state = location
        .split("state=")
        .nth(1)
        .unwrap_or_default()
        .split('&')
        .next()
        .unwrap_or_default()
        .to_owned();
    // A state for another connector.
    app.get(format!("/cabinet/connections/callback/dropbox?code=x&state={state}"))
        .await
        .assert_unprocessable();
    // A callback without a code.
    app.get(format!("/cabinet/connections/callback/graph?state={state}"))
        .await
        .assert_unprocessable();
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_connection_clears_its_rules_and_refuses_a_bad_policy(app: Application) -> laravel::Result<()> {
    storage::fake("local")?;
    let id = connect(&app, "fake", "rules-clear", "connections/rules").await;
    app.patch(format!("/cabinet/connections/{id}"))
        .json(json!({ "rules": { "accepts": ["pdf"] } }))
        .await
        .assert_ok()
        .assert_json_path("rules.accepts.0", "pdf");
    app.patch(format!("/cabinet/connections/{id}"))
        .json(json!({ "rules": null }))
        .await
        .assert_ok()
        .assert_json_path("rules", json!(null));
    app.patch(format!("/cabinet/connections/{id}"))
        .json(json!({ "rules": { "accepts": "nope" } }))
        .await
        .assert_unprocessable();
    app.patch(format!("/cabinet/connections/{id}"))
        .json(json!({ "policy": { "on_change": "nope" } }))
        .await
        .assert_unprocessable();
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_connection_needs_its_required_credentials(app: Application) -> laravel::Result<()> {
    #[cfg(feature = "filesystem")]
    {
        app.post("/cabinet/connections")
            .json(json!({
                "connector": "s3",
                "name": "Files",
                "mount": "connections/s3",
                "config": { "bucket": "acme", "region": "eu-central-1" },
                "credentials": { "key": "" },
            }))
            .await
            .assert_unprocessable()
            .assert_json_fragment(json!({
                "errors": {
                    "credentials.key": ["Access key ID is required"],
                    "credentials.secret": ["Secret access key is required"],
                }
            }));
    }
    Ok(())
}

#[laravel::test(app = common::create)]
async fn searches_the_mount_or_filters_the_page(app: Application) -> laravel::Result<()> {
    storage::fake("local")?;
    {
        let mut state = FAKE.lock().unwrap();
        state.file("search", "front.jpg", "front.jpg", None, &png(4, 4));
        state.file("search", "back.jpg", "back.jpg", None, &png(4, 4));
    }
    connect(&app, "fake", "search", "connections/search").await;
    let found = app.get("/cabinet/folders?path=connections/search&search=front").await;
    found.assert_ok();
    assert_eq!(found.json()["remote"].as_array().unwrap().len(), 1);
    assert_eq!(found.json()["remote"][0]["name"], "front.jpg");

    // A connector without a search asks for the page, then cabinet filters it.
    {
        let mut state = FAKE.lock().unwrap();
        state.file("search-path", "front.jpg", "front.jpg", None, &png(4, 4));
        state.file("search-path", "back.jpg", "back.jpg", None, &png(4, 4));
    }
    connect(&app, "fake-path", "search-path", "connections/path").await;
    let found = app.get("/cabinet/folders?path=connections/path&search=front").await;
    found.assert_ok();
    assert_eq!(found.json()["remote"].as_array().unwrap().len(), 1);

    // A path below a mount that names items by path lists the folder inside the root.
    let inner = app.get("/cabinet/folders?path=connections/path/sub").await;
    inner.assert_ok();
    assert_eq!(inner.json()["remote"].as_array().unwrap().len(), 0);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn thumbnails_are_missing_when_the_connector_has_none(app: Application) -> laravel::Result<()> {
    storage::fake("local")?;
    let id = connect(&app, "fake-path", "thumb-none", "connections/thumbs").await;
    app.get(format!("/cabinet/connections/{id}/thumbnails/x"))
        .await
        .assert_not_found();
    let id = connect(&app, "fake", "thumb-missing", "connections/thumbs2").await;
    app.get(format!("/cabinet/connections/{id}/thumbnails/x"))
        .await
        .assert_not_found();
    Ok(())
}

#[laravel::test(app = common::create)]
async fn the_sync_logs_a_connection_that_cannot_run(app: Application) -> laravel::Result<()> {
    storage::fake("local")?;
    let id = connect(&app, "fake", "gone", "connections/gone").await;
    cabinet::tables::table(cabinet::tables::CONNECTIONS)
        .filter(col("id").eq(id.as_str()))
        .update(values! { connector: "gone" })
        .await?;
    app.command("cabinet:sync").await.assert_successful();
    app.post(format!("/cabinet/connections/{id}/sync"))
        .await
        .assert_status(202);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn the_sync_skips_failed_connections_and_exhausted_copies(app: Application) -> laravel::Result<()> {
    storage::fake("local")?;
    {
        let mut state = FAKE.lock().unwrap();
        state.file("exhausted", "pending.pdf", "pending.pdf", None, PDF);
    }
    let id = connect(&app, "fake", "exhausted", "connections/marketing").await;
    let connection = Connection::find_or_fail(&id).await?;
    let pending = Folder::at(connection.mount.clone())
        .use_remote(&connection, "pending.pdf")
        .await?;
    FAKE.lock().unwrap().unauthorize("exhausted");
    app.command("cabinet:sync").await.assert_successful();
    let entry = cabinet::Entry::find_or_fail(&pending.id).await?;
    assert_eq!(entry.remote.as_ref().unwrap().state.as_deref(), Some("ready"));
    assert_eq!(
        Connection::find_or_fail(&id).await?.state,
        cabinet::ConnectionState::Failed
    );
    // The failed connection is skipped on the next run.
    app.command("cabinet:sync").await.assert_successful();

    // A copy that used its attempts is not tried again.
    {
        let mut state = FAKE.lock().unwrap();
        state.file("attempts", "pending.pdf", "pending.pdf", None, PDF);
    }
    let id = connect(&app, "fake", "attempts", "connections/attempts").await;
    let connection = Connection::find_or_fail(&id).await?;
    let pending = Folder::at(connection.mount.clone())
        .use_remote(&connection, "pending.pdf")
        .await?;
    cabinet::tables::table(cabinet::tables::ENTRIES)
        .filter(col("id").eq(pending.id.as_str()))
        .update(values! {
            sync_state: "failed",
            metadata: json!({ "error": { "attempts": cabinet::MAX_ATTEMPTS, "message": "x" } })
        })
        .await?;
    app.command("cabinet:sync").await.assert_successful();
    let entry = cabinet::Entry::find_or_fail(&pending.id).await?;
    assert_eq!(entry.remote.as_ref().unwrap().state.as_deref(), Some("failed"));
    Ok(())
}

fn zero_remote_limit() -> Application {
    common::configure()
        .with_env("CABINET_REMOTE_MAX_MEGABYTES", "0")
        .create()
}

#[laravel::test(app = zero_remote_limit)]
async fn a_remote_file_larger_than_the_limit_fails(app: Application) -> laravel::Result<()> {
    storage::fake("local")?;
    {
        let mut state = FAKE.lock().unwrap();
        state.file("limit", "big.pdf", "big.pdf", None, PDF);
    }
    let id = connect(&app, "fake", "limit", "connections/limit").await;
    let connection = Connection::find_or_fail(&id).await?;
    let entry = Folder::at(connection.mount.clone())
        .use_remote(&connection, "big.pdf")
        .await?;
    copy_job(&app, &entry).await;
    let entry = cabinet::Entry::find_or_fail(&entry.id).await?;
    assert_eq!(entry.remote.as_ref().unwrap().state.as_deref(), Some("failed"));
    assert!(
        entry.data().await?.sync.unwrap().error.unwrap().contains("larger than"),
        "{entry:?}"
    );

    // A file without a size is measured after it is read.
    {
        let mut state = FAKE.lock().unwrap();
        state.file("limit", "unknown.pdf", "unknown.pdf", None, PDF);
        state.items.get_mut("limit:unknown.pdf").unwrap().size = None;
    }
    let connection = Connection::find_or_fail(&id).await?;
    let unknown = Folder::at(connection.mount.clone())
        .use_remote(&connection, "unknown.pdf")
        .await?;
    copy_job(&app, &unknown).await;
    let unknown = cabinet::Entry::find_or_fail(&unknown.id).await?;
    assert!(
        unknown
            .data()
            .await?
            .sync
            .unwrap()
            .error
            .unwrap()
            .contains("larger than"),
        "{unknown:?}"
    );
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_changed_or_mistyped_remote_file_fails_the_copy(app: Application) -> laravel::Result<()> {
    storage::fake("local")?;
    let photo = png(4, 4);
    {
        let mut state = FAKE.lock().unwrap();
        state.file("mismatch", "a.png", "a.png", None, &photo);
    }
    let id = connect(&app, "fake", "mismatch", "connections/mismatch").await;
    let connection = Connection::find_or_fail(&id).await?;
    let entry = Folder::at(connection.mount.clone())
        .use_remote(&connection, "a.png")
        .await?;

    FAKE.lock().unwrap().items.get_mut("mismatch:a.png").unwrap().size = Some(999);
    copy_job(&app, &entry).await;
    let failed = cabinet::Entry::find_or_fail(&entry.id).await?;
    assert!(
        failed
            .data()
            .await?
            .sync
            .unwrap()
            .error
            .unwrap()
            .contains("changed while copying"),
        "{failed:?}"
    );

    {
        let mut state = FAKE.lock().unwrap();
        let item = state.items.get_mut("mismatch:a.png").unwrap();
        item.size = Some(photo.len() as u64);
        item.kind = cabinet::Kind::Video;
    }
    copy_job(&app, &entry).await;
    let failed = cabinet::Entry::find_or_fail(&entry.id).await?;
    assert!(
        failed
            .data()
            .await?
            .sync
            .unwrap()
            .error
            .unwrap()
            .contains("is image, not video"),
        "{failed:?}"
    );
    Ok(())
}

#[laravel::test(app = common::create)]
async fn the_copy_action_copies_pending_remote_files(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("local")?;
    {
        let mut state = FAKE.lock().unwrap();
        state.file("copy-to", "one.pdf", "one.pdf", None, PDF);
        state.file("copy-to", "gone.pdf", "gone.pdf", None, PDF);
    }
    let id = connect(&app, "fake", "copy-to", "connections/copy-to").await;
    let connection = Connection::find_or_fail(&id).await?;
    let pending = Folder::at(connection.mount.clone())
        .use_remote(&connection, "one.pdf")
        .await?;
    let gone = Folder::at(connection.mount.clone())
        .use_remote(&connection, "gone.pdf")
        .await?;
    FAKE.lock().unwrap().remove("copy-to", "gone.pdf");
    // The dispatched job may have copied the item already; make the entry wait again, without bytes.
    cabinet::tables::table(cabinet::tables::ENTRIES)
        .filter(col("id").eq(gone.id.as_str()))
        .update(values! { path: Option::<String>::None, sync_state: "pending" })
        .await?;

    app.post("/cabinet/actions/copy-to-cabinet")
        .json(json!({ "entries": [pending.id], "input": { "folder": "local-copies" } }))
        .await
        .assert_ok()
        .assert_json_count_at("entries", 1);
    let copies = Folder::parse("local-copies")?.entries().await?;
    assert_eq!(copies.len(), 1);
    let file = copies[0].file.clone().unwrap();
    assert_eq!(disk.get(&file.path).await?, PDF);

    app.post("/cabinet/actions/copy-to-cabinet")
        .json(json!({ "entries": [gone.id], "input": { "folder": "local-copies" } }))
        .await
        .assert_status(409);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_remote_item_can_only_be_used_inside_its_mount(app: Application) -> laravel::Result<()> {
    storage::fake("local")?;
    {
        let mut state = FAKE.lock().unwrap();
        state.file("outside", "one.pdf", "one.pdf", None, PDF);
    }
    let id = connect(&app, "fake", "outside", "connections/marketing").await;
    let connection = Connection::find_or_fail(&id).await?;
    let error = Folder::parse("elsewhere")?
        .use_remote(&connection, "one.pdf")
        .await
        .unwrap_err();
    assert!(
        matches!(&error, cabinet::Error::Rejected(message) if message.contains("isn't inside the mount")),
        "{error}"
    );
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_change_for_an_item_without_an_entry_is_ignored(app: Application) -> laravel::Result<()> {
    storage::fake("local")?;
    {
        let mut state = FAKE.lock().unwrap();
        state.file("ignore", "front.jpg", "front.jpg", None, &png(4, 4));
        let item = state.items["ignore:front.jpg"].clone();
        state.push_changes(
            "ignore",
            cabinet::Changes {
                changed: vec![item],
                cursor: Some("c1".to_owned()),
                ..cabinet::Changes::default()
            },
        );
    }
    let id = connect(&app, "fake", "ignore", "connections/ignore").await;
    app.command("cabinet:sync").await.assert_successful();
    let connection = Connection::find_or_fail(&id).await?;
    assert_eq!(connection.entries().await?.len(), 0);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn the_refresh_action_updates_or_marks_a_remote_entry(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("local")?;
    {
        let mut state = FAKE.lock().unwrap();
        state.file("refresh", "one.pdf", "one.pdf", None, PDF);
    }
    let id = connect(&app, "fake", "refresh", "connections/refresh").await;
    let connection = Connection::find_or_fail(&id).await?;
    let entry = Folder::at(connection.mount.clone())
        .use_remote(&connection, "one.pdf")
        .await?;
    copy_job(&app, &entry).await;

    // A new version is copied again.
    FAKE.lock().unwrap().change("refresh", "one.pdf", "v2", b"new bytes");
    app.post("/cabinet/actions/refresh")
        .json(json!({ "entries": [entry.id] }))
        .await
        .assert_ok()
        .assert_json_count_at("entries", 1);
    let refreshed = cabinet::Entry::find_or_fail(&entry.id).await?;
    assert_eq!(refreshed.remote.as_ref().unwrap().version.as_deref(), Some("v2"));
    assert_eq!(disk.get(&refreshed.file.unwrap().path).await?, b"new bytes".to_vec());

    // The same version changes nothing.
    app.post("/cabinet/actions/refresh")
        .json(json!({ "entries": [entry.id] }))
        .await
        .assert_ok()
        .assert_json_count_at("entries", 0);

    // A missing item follows the delete policy, and a refused stat is an error.
    FAKE.lock().unwrap().remove("refresh", "one.pdf");
    app.post("/cabinet/actions/refresh")
        .json(json!({ "entries": [entry.id] }))
        .await
        .assert_ok();
    let missing = cabinet::Entry::find_or_fail(&entry.id).await?;
    assert_eq!(missing.remote.as_ref().unwrap().state.as_deref(), Some("missing"));

    FAKE.lock().unwrap().unauthorize_stat("refresh");
    app.post("/cabinet/actions/refresh")
        .json(json!({ "entries": [entry.id] }))
        .await
        .assert_status(401);
    Ok(())
}

fn app_with_metadata() -> Application {
    common::configure_with(common::provider().before_adding(|mut adding| async move {
        adding.app = Some(json!({ "approved": true }));
        Ok(adding)
    }))
    .create()
}

#[laravel::test(app = app_with_metadata)]
async fn a_remote_copy_keeps_the_app_metadata(app: Application) -> laravel::Result<()> {
    storage::fake("local")?;
    {
        let mut state = FAKE.lock().unwrap();
        state.file("app-meta", "one.pdf", "one.pdf", None, PDF);
    }
    let id = connect(&app, "fake", "app-meta", "connections/app-meta").await;
    let connection = Connection::find_or_fail(&id).await?;
    let entry = Folder::at(connection.mount.clone())
        .use_remote(&connection, "one.pdf")
        .await?;
    copy_job(&app, &entry).await;
    let entry = cabinet::Entry::find_or_fail(&entry.id).await?;
    assert_eq!(entry.metadata["app"], json!({ "approved": true }));
    Ok(())
}
