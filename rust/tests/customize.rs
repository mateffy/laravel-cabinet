//! Events, hooks, server actions of the app, and the escape hatches: a folder's own disk and
//! validator, the storage layout, the kind detection, extra fields, reserved paths, and the schema
//! version.

mod common;

use cabinet::actions::{ActionInput, ActionResult, ServerAction};
use cabinet::events::{Added, Deleted, Duplicated, FolderCreated, Referenced, Updated};
use cabinet::{CabinetServiceProvider, Candidate, Error, Folder, FolderPath, HasReferencesExt, Kind, reject};
use common::{Listing, ListingRef, PDF, png};
use laravel::db::{col, values};
use laravel::storage;
use laravel::testing::prelude::*;
use serde_json::{Map, json};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, cabinet::Folders)]
enum VaultFolder {
    #[folder("signed", disk = "public", validate = signed_only)]
    Signed,
}

fn signed_only(candidate: &Candidate<'_>) -> Result<(), String> {
    if candidate.name.contains("signed") {
        Ok(())
    } else {
        Err("this folder accepts signed files only".to_owned())
    }
}

fn extension_is(name: &str, extension: &str) -> bool {
    std::path::Path::new(name)
        .extension()
        .is_some_and(|found| found.eq_ignore_ascii_case(extension))
}

fn provider() -> CabinetServiceProvider {
    common::provider()
        .fixed::<VaultFolder>("vault")
        .before_adding(|mut adding| async move {
            if extension_is(&adding.name, "exe") {
                return Err(reject("programs are not allowed"));
            }
            if adding.folder.as_str() == "drop" {
                adding.folder = FolderPath::parse("sorted")?;
            }
            adding.app = Some(json!({ "by": "hook" }));
            Ok(adding)
        })
        .before_updating(|mut updating| async move {
            updating.name = updating.name.replace(' ', "-");
            Ok(updating)
        })
        .before_deleting(|deleting| async move {
            if deleting.entry.name == "keep.txt" {
                return Err(reject("this file stays"));
            }
            Ok(())
        })
        .before_referencing(|referencing| async move {
            if referencing.entry.name.starts_with("draft") {
                return Err(reject("drafts can't be used"));
            }
            Ok(())
        })
        .layout(|entry, name| format!("media/{}/{}/{name}", entry.kind, entry.id))
        .kind_of(|mime, name| {
            if extension_is(name, "scan") {
                Kind::Pdf
            } else {
                Kind::detect(mime, name)
            }
        })
        .extra(|entry| {
            let mut extra = Map::new();
            extra.insert("approved".to_owned(), json!(entry.name.starts_with("ok")));
            extra
        })
        .action(
            ServerAction::new("shout", "Shout")
                .icon("megaphone")
                .kinds([Kind::Text])
                .folders(["inbox"])
                .input(ActionInput::select(
                    "volume",
                    "Volume",
                    [("loud", "Loud"), ("quiet", "Quiet")],
                ))
                .handle(|run| async move {
                    let volume = run.input_str("volume").unwrap_or("quiet").to_owned();
                    Ok(ActionResult::new().message(format!("{} {volume}", run.entries[0].name)))
                }),
        )
        .without_action("download")
}

fn create() -> Application {
    common::configure_with(provider()).create()
}

#[laravel::test(app = create)]
async fn hooks_change_and_refuse_what_is_added(_app: Application) -> laravel::Result<()> {
    storage::fake("local")?;
    let entry = Folder::parse("drop")?.add_bytes("report.txt", "fine").await?;
    assert_eq!(entry.folder.as_str(), "sorted");
    assert_eq!(entry.metadata["app"], json!({ "by": "hook" }));

    let error = Folder::parse("inbox")?.add_bytes("setup.exe", "MZ").await.unwrap_err();
    assert!(matches!(error, Error::Rejected(_)));
    assert_eq!(error.to_string(), "programs are not allowed");
    Ok(())
}

#[laravel::test(app = create)]
async fn hooks_change_updates_and_refuse_deletes_and_references(_app: Application) -> laravel::Result<()> {
    storage::fake("local")?;
    let inbox = Folder::parse("inbox")?;
    let mut entry = inbox.add_bytes("a.txt", "a").await?;
    entry.rename("my notes.txt").await?;
    assert_eq!(entry.name, "my-notes.txt");

    let keep = inbox.add_bytes("keep.txt", "k").await?;
    assert_eq!(keep.delete().await.unwrap_err().to_string(), "this file stays");

    let draft = inbox.add_bytes("draft.png", png(4, 4)).await?;
    let error = Listing { id: 1 }
        .references(ListingRef::Gallery)
        .attach(&draft)
        .await
        .unwrap_err();
    assert_eq!(error.to_string(), "drafts can't be used");
    Ok(())
}

#[laravel::test(app = create)]
async fn after_events_are_dispatched(_app: Application) -> laravel::Result<()> {
    storage::fake("local")?;
    let events = laravel::event::fake();
    let folder = Folder::root().create("events").await?;
    let mut entry = folder.add_bytes("photo.png", png(4, 4)).await?;
    entry.rename("picture.png").await?;
    let copy = entry.duplicate_to(folder.path()).await?;
    Listing { id: 1 }.references(ListingRef::Cover).attach(&copy).await?;
    entry.delete().await?;

    events.assert_dispatched_where::<FolderCreated>(|event| event.path.as_str() == "events");
    events.assert_dispatched_times::<Added>(1);
    events.assert_dispatched_where::<Updated>(|event| event.entry.name == "picture.png");
    events.assert_dispatched_where::<Duplicated>(|event| event.duplicate.id == copy.id);
    events.assert_dispatched_where::<Referenced>(|event| event.reference.role == "cover");
    events.assert_dispatched::<Deleted>();
    Ok(())
}

#[laravel::test(app = create)]
async fn a_fixed_folder_has_its_own_disk_and_validator(_app: Application) -> laravel::Result<()> {
    storage::fake("local")?;
    let public = storage::fake("public")?;
    let signed = Folder::parse("vault/signed")?;
    let error = signed.add_bytes("offer.pdf", PDF).await.unwrap_err();
    assert_eq!(error.to_string(), "this folder accepts signed files only");

    let nested = signed.create("2026").await?;
    let entry = nested.add_bytes("offer-signed.pdf", PDF).await?;
    let file = entry.file.unwrap();
    assert_eq!(file.disk, "public");
    public.assert_exists(&file.path).await;
    Ok(())
}

#[laravel::test(app = create)]
async fn the_layout_and_the_kind_detection_can_be_replaced(_app: Application) -> laravel::Result<()> {
    let disk = storage::fake("local")?;
    let entry = Folder::parse("inbox")?.add_bytes("page.scan", "scanned").await?;
    assert_eq!(entry.kind, Kind::Pdf);
    let path = entry.file.clone().unwrap().path;
    assert_eq!(path, format!("media/pdf/{}/original.scan", entry.id));
    disk.assert_exists(&path).await;
    Ok(())
}

#[laravel::test(app = create)]
async fn entries_carry_extra_fields_and_app_actions(app: Application) -> laravel::Result<()> {
    storage::fake("local")?;
    let entry = Folder::parse("inbox")?.add_bytes("ok.txt", "fine").await?;
    let listing = app.get("/cabinet/folders?path=inbox").await;
    listing.assert_ok().assert_json_path("entries.0.extra.approved", true);
    let names: Vec<String> = listing.json()["actions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|action| action["name"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(
        names,
        [
            "rename",
            "move",
            "duplicate",
            "delete",
            "refresh",
            "copy-to-cabinet",
            "detach",
            "shout"
        ]
    );
    assert_eq!(
        listing.json()["actions"][7],
        json!({
            "name": "shout", "label": "Shout", "icon": "megaphone", "kinds": ["text"], "sources": [],
            "many": false, "confirm": null, "danger": false,
            "input": [{ "name": "volume", "label": "Volume", "type": "select", "options": [{ "value": "loud", "label": "Loud" }, { "value": "quiet", "label": "Quiet" }] }],
        })
    );

    app.post("/cabinet/actions/shout")
        .json(json!({ "entries": [entry.id], "input": { "volume": "loud" } }))
        .await
        .assert_ok()
        .assert_json(json!({ "message": "ok.txt loud", "refresh": false, "download_url": null, "redirect_url": null, "entries": [] }));
    let elsewhere = Folder::parse("other")?.add_bytes("ok.txt", "fine").await?;
    app.post("/cabinet/actions/shout")
        .json(json!({ "entries": [elsewhere.id] }))
        .await
        .assert_unprocessable();
    app.post("/cabinet/actions/download")
        .json(json!({ "entries": [entry.id] }))
        .await
        .assert_not_found();
    Ok(())
}

#[laravel::test(app = common::create)]
async fn folders_that_start_with_an_at_sign_are_reserved(_app: Application) -> laravel::Result<()> {
    storage::fake("local")?;
    let feed = FolderPath::parse("connections/teams/@recent")?;
    assert!(feed.is_reserved());
    let error = Folder::at(feed).add_bytes("a.txt", "a").await.unwrap_err();
    assert_eq!(
        error.to_string(),
        "the path `connections/teams/@recent` is not valid: a segment that starts with `@` is reserved"
    );
    assert!(matches!(
        Folder::root().create("@shared").await.unwrap_err(),
        Error::InvalidPath { .. }
    ));
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_newer_schema_version_is_refused(_app: Application) -> laravel::Result<()> {
    cabinet::tables::check_schema().await?;
    cabinet::tables::table(cabinet::tables::META)
        .filter(col("key").eq("schema_version"))
        .update(values! { value: "3" })
        .await?;
    let error = cabinet::tables::check_schema().await.unwrap_err();
    assert!(error.to_string().contains("schema version 3"), "{error}");
    Ok(())
}
