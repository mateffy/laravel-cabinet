//! The HTTP API: listing, uploading, links, files, variants, and the authorizer.

mod common;

use cabinet::{CabinetServiceProvider, HasFolderExt};
use common::{ACME, ContactFolder, PDF, png};
use laravel::http::client::Attachment;
use laravel::storage;
use laravel::testing::prelude::*;
use serde_json::json;

#[laravel::test(app = common::create)]
async fn lists_a_folder_as_json(app: Application) -> laravel::Result<()> {
    storage::fake("local")?;
    ACME.files(ContactFolder::Documents).add_bytes("offer.pdf", PDF).await?;

    app.get("/cabinet/folders?path=crm/contacts/1/documents")
        .await
        .assert_ok()
        .assert_json(json!({
            "folder": { "path": "crm/contacts/1/documents", "label": "Contracts & letters", "kind": "fixed", "editable": false },
            "breadcrumbs": [{ "label": "Files" }, { "label": "Crm" }, { "label": "Contacts" }, { "label": "Acme Corp" }, { "label": "Contracts & letters" }],
            "entries": [{ "name": "offer.pdf", "kind": "pdf", "source": "disk", "mime": "application/pdf", "preview": { "type": "pdf" } }],
        }));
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
        "entry": { "name": "photo.png", "kind": "image", "folder": "crm/contacts/1/images" },
        "replaced": [],
    }));
    assert_eq!(ACME.files(ContactFolder::Images).entries().await?.len(), 1);

    app.post("/cabinet/entries")
        .form([("folder", "crm/contacts/1/images")])
        .attach("file", Attachment::from_data(PDF.to_vec(), "offer.pdf"))
        .await
        .assert_unprocessable();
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

    app.patch(format!("/cabinet/entries/{id}"))
        .json(json!({ "name": "Favourite song" }))
        .await
        .assert_ok()
        .assert_json_path("name", "Favourite song");
    app.post(format!("/cabinet/entries/{id}/copies"))
        .json(json!({ "folder": "crm/contacts/1" }))
        .await
        .assert_created();
    app.get(format!("/cabinet/entries/{id}"))
        .await
        .assert_ok()
        .assert_json_count_at("usages", 1);
    app.delete(format!("/cabinet/entries/{id}")).await.assert_no_content();
    app.get(format!("/cabinet/entries/{id}")).await.assert_not_found();
    Ok(())
}

#[laravel::test(app = common::create)]
async fn creates_renames_and_deletes_folders(app: Application) -> laravel::Result<()> {
    app.post("/cabinet/folders")
        .json(json!({ "parent": "crm/contacts/1/images", "name": "Site visit" }))
        .await
        .assert_created()
        .assert_json_path("path", "crm/contacts/1/images/Site visit");
    app.patch("/cabinet/folders")
        .json(json!({ "path": "crm/contacts/1/images/Site visit", "name": "Visit" }))
        .await
        .assert_ok()
        .assert_json_path("path", "crm/contacts/1/images/Visit");
    app.patch("/cabinet/folders")
        .json(json!({ "path": "crm/contacts/1/images", "name": "Pictures" }))
        .await
        .assert_forbidden();
    app.delete("/cabinet/folders?path=crm/contacts/1/images/Visit")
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
        .assert_header("content-type", "application/pdf");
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
    let response = app.get(format!("/cabinet/entries/{}/variants/thumb", photo.id)).await;
    response.assert_ok().assert_header("content-type", "image/webp");

    let file = cabinet::StoredFile::find(&photo.file.unwrap().id).await?.unwrap();
    let thumb = &file.variants["thumb"];
    assert_eq!((thumb.width, thumb.height), (64, 64));
    assert!(thumb.path.ends_with("/thumb.webp"));
    assert_eq!(file.metadata["width"], 120);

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
async fn the_authorizer_decides(app: Application) -> laravel::Result<()> {
    storage::fake("local")?;
    let secret = cabinet::Folder::parse("secret")?.add_bytes("plans.txt", "top").await?;
    app.get("/cabinet/folders?path=secret").await.assert_forbidden();
    app.get(format!("/cabinet/entries/{}/content", secret.id))
        .await
        .assert_forbidden();
    app.delete(format!("/cabinet/entries/{}", secret.id))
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
    Ok(())
}

#[laravel::test]
async fn the_app_does_not_start_with_the_api_and_no_authorizer() {
    let error = common::configure_with(CabinetServiceProvider::new())
        .create()
        .boot()
        .await
        .expect_err("booting should fail")
        .to_string();
    assert!(error.contains("no authorizer is registered"), "{error}");

    common::configure_with(CabinetServiceProvider::new())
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
    let error = common::configure_with(provider)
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
