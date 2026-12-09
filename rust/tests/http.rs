//! The HTTP API: listing, uploading, links, duplicates, references, files, variants, actions,
//! and the authorizer.

mod common;

use cabinet::{CabinetServiceProvider, HasFolderExt, HasReferencesExt};
use common::{ACME, ContactFolder, Listing, ListingRef, PDF, png};
use laravel::http::client::Attachment;
use laravel::storage;
use laravel::testing::prelude::*;
use serde_json::json;

#[laravel::test(app = common::create)]
async fn lists_a_folder_as_json(app: Application) -> laravel::Result<()> {
    storage::fake("local")?;
    ACME.files(ContactFolder::Documents).add_bytes("offer.pdf", PDF).await?;

    let listing = app.get("/cabinet/folders?path=crm/contacts/1/documents").await;
    listing.assert_ok().assert_json(json!({
        "folder": { "path": "crm/contacts/1/documents", "label": "Contracts & letters", "kind": "fixed", "editable": false },
        "breadcrumbs": [{ "label": "Files" }, { "label": "Crm" }, { "label": "Contacts" }, { "label": "Acme Corp" }, { "label": "Contracts & letters" }],
        "entries": [{ "name": "offer.pdf", "kind": "pdf", "source": "disk", "mime": "application/pdf", "preview": { "type": "pdf" }, "sync": null, "extra": {} }],
        "remote": [],
        "cursor": null,
    }));
    let body = listing.json();
    let actions: Vec<&str> = body["actions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|action| action["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        actions,
        [
            "download",
            "rename",
            "move",
            "duplicate",
            "delete",
            "refresh",
            "copy-to-cabinet",
            "detach"
        ]
    );
    let mut expected = vec![
        "record",
        "link",
        "youtube",
        "vimeo",
        "graph",
        "google",
        "dropbox",
        "fake",
        "fake-path",
    ];
    if cfg!(feature = "filesystem") {
        expected.splice(7..7, ["sftp", "ftp", "webdav", "s3"]);
    }
    assert_eq!(body["actions"][5]["sources"], json!(expected));
    let created_at = body["entries"][0]["created_at"].as_str().unwrap();
    assert!(created_at.ends_with('Z') && created_at.len() == 20, "{created_at}");

    app.get("/cabinet/folders?path=crm/contacts/1/documents&search=nothing")
        .await
        .assert_ok()
        .assert_json_count_at("entries", 0);
    app.get("/cabinet/folders?path=nowhere").await.assert_not_found();
    app.get("/cabinet/folders?path=a/../b").await.assert_unprocessable();
    Ok(())
}

#[laravel::test(app = common::create)]
async fn uploads_into_a_folder(app: Application) -> laravel::Result<()> {
    storage::fake("local")?;
    let response = app
        .post("/cabinet/entries")
        .form([("folder", "crm/contacts/1/images")])
        .attach("file", Attachment::from_data(png(32, 16), "photo.png"))
        .await;
    response.assert_created().assert_json(json!({
        "entry": { "name": "photo.png", "kind": "image", "folder": "crm/contacts/1/images", "mime": "image/png" },
        "replaced": [],
    }));
    assert_eq!(ACME.files(ContactFolder::Images).entries().await?.len(), 1);

    app.post("/cabinet/entries")
        .form([("folder", "crm/contacts/1/images")])
        .attach("file", Attachment::from_data(PDF.to_vec(), "offer.pdf"))
        .header("accept", "application/json")
        .await
        .assert_unprocessable()
        .assert_json_path("message", "this folder accepts image, not pdf");
    Ok(())
}

#[laravel::test(app = common::create)]
async fn the_type_of_an_upload_comes_from_its_bytes(app: Application) -> laravel::Result<()> {
    storage::fake("local")?;
    app.post("/cabinet/entries")
        .form([("folder", "inbox")])
        .attach("file", Attachment::from_data(png(4, 4), "notes.txt"))
        .await
        .assert_created()
        .assert_json_path("entry.kind", "image")
        .assert_json_path("entry.mime", "image/png");
    Ok(())
}

#[laravel::test(app = common::create)]
async fn adds_links_and_manages_entries(app: Application) -> laravel::Result<()> {
    storage::fake("local")?;
    let created = app
        .post("/cabinet/links")
        .json(json!({ "folder": "shared/music", "url": "spotify:track:4uLU6hMCjMI75M1A2tKUQC" }))
        .await;
    created.assert_created().assert_json_path("entry.kind", "audio");
    let id = created.json()["entry"]["id"].as_str().unwrap().to_owned();
    assert_eq!(id.len(), 26);
    assert_eq!(id, id.to_ascii_lowercase());

    app.patch(format!("/cabinet/entries/{id}"))
        .json(json!({ "name": "Favourite song" }))
        .await
        .assert_ok()
        .assert_json_path("name", "Favourite song");
    app.post(format!("/cabinet/entries/{id}/duplicates"))
        .json(json!({ "folder": "crm/contacts/1" }))
        .await
        .assert_created()
        .assert_json_path("folder", "crm/contacts/1")
        .assert_json_path("name", "Favourite song");
    app.get(format!("/cabinet/entries/{id}"))
        .await
        .assert_ok()
        .assert_json_count_at("references", 0);
    app.delete(format!("/cabinet/entries/{id}")).await.assert_no_content();
    app.get(format!("/cabinet/entries/{id}"))
        .header("accept", "application/json")
        .await
        .assert_not_found()
        .assert_json_path("message", format!("no entry `{id}`"));
    Ok(())
}

#[laravel::test(app = common::create)]
async fn duplicates_copy_the_bytes(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("local")?;
    let pdf = ACME.files(ContactFolder::Documents).add_bytes("offer.pdf", PDF).await?;
    let response = app
        .post(format!("/cabinet/entries/{}/duplicates", pdf.id))
        .json(json!({}))
        .await;
    response
        .assert_created()
        .assert_json_path("folder", "crm/contacts/1/documents");
    let copy = cabinet::Entry::find_or_fail(response.json()["id"].as_str().unwrap()).await?;
    let (original, duplicate) = (pdf.file.unwrap(), copy.file.unwrap());
    assert_ne!(original.path, duplicate.path);
    assert_eq!(duplicate.path, format!("cabinet/{}/original.pdf", copy.id));
    assert_eq!(disk.get(&duplicate.path).await?, PDF);

    app.post(format!("/cabinet/entries/{}/duplicates", copy.id))
        .json(json!({ "folder": "crm/contacts/1/images" }))
        .await
        .assert_unprocessable();
    Ok(())
}

#[laravel::test(app = common::create)]
async fn shows_where_an_entry_is_used_and_refuses_restricted_deletes(app: Application) -> laravel::Result<()> {
    storage::fake("local")?;
    let pdf = ACME.files(ContactFolder::Documents).add_bytes("lease.pdf", PDF).await?;
    Listing { id: 7 }.references(ListingRef::Contract).attach(&pdf).await?;

    app.get(format!("/cabinet/entries/{}", pdf.id))
        .await
        .assert_ok()
        .assert_json(json!({
            "references": [{ "model_type": "listing", "model_key": "7", "role": "contract", "position": 0, "title": "Listing #7", "url": "/listings/7" }],
        }));
    app.delete(format!("/cabinet/entries/{}", pdf.id))
        .header("accept", "application/json")
        .await
        .assert_status(409)
        .assert_json_path("message", "this entry is used by Listing #7 as contract");
    Ok(())
}

#[laravel::test(app = common::create)]
async fn creates_renames_and_deletes_folders(app: Application) -> laravel::Result<()> {
    app.post("/cabinet/folders")
        .json(json!({ "parent": "crm/contacts/1/images", "name": "Site visit" }))
        .await
        .assert_created()
        .assert_json(json!({ "path": "crm/contacts/1/images/Site visit", "name": "Site visit", "label": "Site visit", "kind": "dynamic", "editable": true }));
    app.patch("/cabinet/folders")
        .json(json!({ "path": "crm/contacts/1/images/Site visit", "name": "Visit" }))
        .await
        .assert_ok()
        .assert_json_path("path", "crm/contacts/1/images/Visit");
    app.patch("/cabinet/folders")
        .json(json!({ "path": "crm/contacts/1/images", "name": "Pictures" }))
        .await
        .assert_forbidden();
    app.post("/cabinet/folders")
        .json(json!({ "parent": "", "name": "@recent" }))
        .await
        .assert_unprocessable();
    app.delete("/cabinet/folders")
        .json(json!({ "path": "crm/contacts/1/images/Visit" }))
        .await
        .assert_no_content();
    Ok(())
}

#[laravel::test(app = common::create)]
async fn serves_files_inline_and_as_downloads(app: Application) -> laravel::Result<()> {
    storage::fake("local")?;
    let pdf = ACME.files(ContactFolder::Documents).add_bytes("offer.pdf", PDF).await?;
    app.get(format!("/cabinet/entries/{}/content", pdf.id))
        .await
        .assert_ok()
        .assert_header("content-type", "application/pdf")
        .assert_header("x-content-type-options", "nosniff");
    let download = app.get(format!("/cabinet/entries/{}/download", pdf.id)).await;
    download.assert_ok();
    assert!(
        download
            .header("content-disposition")
            .unwrap_or_default()
            .contains("attachment")
    );

    let svg = cabinet::Folder::parse("uploads")?
        .add_bytes(
            "logo.svg",
            "<svg xmlns='http://www.w3.org/2000/svg'><script>alert(1)</script></svg>",
        )
        .await?;
    app.get(format!("/cabinet/entries/{}/content", svg.id))
        .await
        .assert_ok()
        .assert_header("content-type", "application/octet-stream");
    Ok(())
}

#[cfg(feature = "native")]
#[laravel::test(app = common::create)]
async fn makes_variants_on_the_first_request(app: Application) -> laravel::Result<()> {
    storage::fake("local")?;
    let photo = ACME
        .files(ContactFolder::Images)
        .add_bytes("photo.png", png(120, 60))
        .await?;
    assert_eq!(photo.metadata["width"], 120);
    let response = app.get(format!("/cabinet/entries/{}/variants/thumb", photo.id)).await;
    response.assert_ok().assert_header("content-type", "image/webp");

    let file = cabinet::Entry::find_or_fail(&photo.id).await?.file.unwrap();
    let thumb = &file.variants["thumb"];
    assert_eq!((thumb.width, thumb.height), (64, 64));
    assert_eq!(thumb.path, format!("cabinet/{}/thumb.webp", photo.id));

    app.get(format!("/cabinet/entries/{}/variants/card", photo.id))
        .await
        .assert_ok()
        .assert_header("content-type", "image/jpeg");
    app.get(format!("/cabinet/entries/{}/variants/huge", photo.id))
        .await
        .assert_not_found();
    Ok(())
}

#[laravel::test(app = common::create)]
async fn runs_the_built_in_actions(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("local")?;
    let documents = ACME.files(ContactFolder::Documents);
    let a = documents.add_bytes("a.txt", "a").await?;
    let b = documents.add_bytes("b.txt", "b").await?;

    app.post("/cabinet/actions/rename")
        .json(json!({ "entries": [a.id], "input": { "name": "alpha.txt" } }))
        .await
        .assert_ok()
        .assert_json(json!({ "refresh": true, "message": null, "entries": [{ "name": "alpha.txt" }] }));
    app.post("/cabinet/actions/rename")
        .json(json!({ "entries": [a.id, b.id], "input": { "name": "x" } }))
        .await
        .assert_unprocessable();
    app.post("/cabinet/actions/duplicate")
        .json(json!({ "entries": [a.id, b.id] }))
        .await
        .assert_ok()
        .assert_json_count_at("entries", 2);
    assert_eq!(documents.entries().await?.len(), 4);
    app.post("/cabinet/actions/download")
        .json(json!({ "entries": [b.id] }))
        .await
        .assert_ok()
        .assert_json_path("download_url", format!("/cabinet/entries/{}/download", b.id));
    app.post("/cabinet/actions/delete")
        .json(json!({ "entries": [a.id, b.id] }))
        .await
        .assert_ok();
    disk.assert_missing(&a.file.unwrap().path).await;
    assert_eq!(documents.entries().await?.len(), 2);
    let link = cabinet::Folder::parse("links")?
        .add_url("https://example.com/terms")
        .await?;
    app.post("/cabinet/actions/refresh")
        .json(json!({ "entries": [link.id] }))
        .await
        .assert_ok()
        .assert_json(json!({ "refresh": true, "entries": [{ "info": { "title": "example.com/terms" } }] }));
    let file = documents.add_bytes("c.txt", "c").await?;
    app.post("/cabinet/actions/refresh")
        .json(json!({ "entries": [file.id] }))
        .header("accept", "application/json")
        .await
        .assert_unprocessable()
        .assert_json_path("message", "the action `refresh` doesn't work on `c.txt`");
    app.post("/cabinet/actions/delete")
        .json(json!({ "entries": [b.id] }))
        .header("accept", "application/json")
        .await
        .assert_unprocessable()
        .assert_json_path("message", "choose at least one entry");
    app.post("/cabinet/actions/explode")
        .json(json!({ "entries": [] }))
        .await
        .assert_not_found();
    Ok(())
}

#[laravel::test(app = common::create)]
async fn the_authorizer_decides(app: Application) -> laravel::Result<()> {
    storage::fake("local")?;
    let secret = cabinet::Folder::parse("secret")?.add_bytes("plans.txt", "top").await?;
    app.get("/cabinet/folders?path=secret")
        .header("accept", "application/json")
        .await
        .assert_forbidden()
        .assert_json_path("message", "this action is not allowed");
    app.get(format!("/cabinet/entries/{}/content", secret.id))
        .await
        .assert_forbidden();
    app.delete(format!("/cabinet/entries/{}", secret.id))
        .await
        .assert_forbidden();
    app.post("/cabinet/actions/delete")
        .json(json!({ "entries": [secret.id] }))
        .await
        .assert_forbidden();
    app.post("/cabinet/folders")
        .json(json!({ "parent": "secret", "name": "more" }))
        .await
        .assert_forbidden();

    let public = cabinet::Folder::parse("inbox")?.add_bytes("note.txt", "hi").await?;
    app.patch(format!("/cabinet/entries/{}", public.id))
        .json(json!({ "folder": "secret" }))
        .await
        .assert_forbidden();
    app.post(format!("/cabinet/entries/{}/duplicates", public.id))
        .json(json!({ "folder": "secret" }))
        .await
        .assert_forbidden();
    Ok(())
}

#[laravel::test]
async fn the_app_does_not_start_with_the_api_and_no_authorizer() {
    let error = common::configure_without_database(CabinetServiceProvider::new())
        .create()
        .boot()
        .await
        .expect_err("booting should fail")
        .to_string();
    assert!(error.contains("no authorizer is registered"), "{error}");

    common::configure_without_database(CabinetServiceProvider::new())
        .with_env("CABINET_ROUTES", "false")
        .create()
        .boot()
        .await
        .expect("without the API, no authorizer is needed");
}

#[laravel::test]
async fn the_app_does_not_start_with_variants_it_does_not_know() {
    let provider = CabinetServiceProvider::new()
        .model::<common::Contact>()
        .authorize(cabinet::AllowAll);
    let error = common::configure_without_database(provider)
        .create()
        .boot()
        .await
        .expect_err("booting should fail")
        .to_string();
    assert!(
        error.contains("uses the variant `thumb`, which isn't registered"),
        "{error}"
    );
}

#[laravel::test(app = common::create)]
async fn files_only_have_contents_and_variants(app: Application) -> laravel::Result<()> {
    storage::fake("local")?;
    let contract = common::Contract { id: 7 };
    let record = ACME.folder().add_record(&contract).await?;
    for route in ["content", "download"] {
        app.get(format!("/cabinet/entries/{}/{route}", record.id))
            .await
            .assert_not_found();
    }
    app.get(format!("/cabinet/entries/{}/variants/thumb", record.id))
        .await
        .assert_redirect_to("/contracts/7");

    // A file that isn't an image falls back to its original.
    let pdf = ACME.files(ContactFolder::Documents).add_bytes("offer.pdf", PDF).await?;
    app.get(format!("/cabinet/entries/{}/variants/thumb", pdf.id))
        .await
        .assert_redirect();
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_link_without_a_thumbnail_has_no_variants(app: Application) -> laravel::Result<()> {
    let link = ACME.folder().add_url("https://example.com/page").await?;
    app.get(format!("/cabinet/entries/{}/variants/thumb", link.id))
        .await
        .assert_redirect_to("https://example.com/page");
    Ok(())
}

#[laravel::test(app = common::create)]
async fn the_move_and_duplicate_actions_take_a_folder(app: Application) -> laravel::Result<()> {
    storage::fake("local")?;
    let documents = ACME.files(ContactFolder::Documents);
    let file = documents.add_bytes("a.txt", "a").await?;
    let archive = documents.create("archive").await?;
    let path = archive.path().as_str().to_owned();
    app.post("/cabinet/actions/move")
        .json(json!({ "entries": [file.id], "input": { "folder": path } }))
        .await
        .assert_ok()
        .assert_json_path("entries.0.folder", path.clone());
    assert_eq!(cabinet::Entry::find_or_fail(&file.id).await?.folder.as_str(), path);
    app.post("/cabinet/actions/duplicate")
        .json(json!({ "entries": [file.id], "input": { "folder": path } }))
        .await
        .assert_ok()
        .assert_json_count_at("entries", 1);
    assert_eq!(archive.entries().await?.len(), 2);
    Ok(())
}
