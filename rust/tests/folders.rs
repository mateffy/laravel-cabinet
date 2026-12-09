//! Folders: fixed, model, and dynamic folders, their rules, and moving them.

mod common;

use cabinet::{Error, Folder, FolderPath, HasFolderExt, Rules};
use common::{ACME, ContactFolder, PDF, png};
use laravel::storage;
use laravel::testing::prelude::*;

fn path(path: &str) -> FolderPath {
    FolderPath::parse(path).unwrap()
}

#[laravel::test(app = common::create)]
async fn the_root_lists_the_way_to_fixed_folders(_app: Application) -> laravel::Result<()> {
    storage::fake("local")?;
    let root = Folder::root().list().await?;
    let names: Vec<_> = root
        .folders
        .iter()
        .map(|folder| (folder.name.as_str(), folder.kind.as_str()))
        .collect();
    assert_eq!(names, [("crm", "structure"), ("shared", "structure")]);
    assert_eq!(root.breadcrumbs.len(), 1);
    assert_eq!(root.breadcrumbs[0].label, "Files");
    Ok(())
}

#[laravel::test(app = common::create)]
async fn model_folders_have_labels_and_fixed_folders(_app: Application) -> laravel::Result<()> {
    storage::fake("local")?;
    let contacts = Folder::parse("crm/contacts")?.list().await?;
    let labels: Vec<_> = contacts.folders.iter().map(|folder| folder.label.as_str()).collect();
    assert_eq!(labels, ["Acme Corp", "Globex"]);

    let acme = ACME.folder().list().await?;
    assert_eq!(acme.folder.label, "Acme Corp");
    let crumbs: Vec<_> = acme.breadcrumbs.iter().map(|crumb| crumb.label.as_str()).collect();
    assert_eq!(crumbs, ["Files", "Crm", "Contacts", "Acme Corp"]);
    let fixed: Vec<_> = acme
        .folders
        .iter()
        .map(|folder| (folder.label.as_str(), folder.editable))
        .collect();
    assert_eq!(
        fixed,
        [
            ("Images", false),
            ("Contracts & letters", false),
            ("Videos", false),
            ("Avatar", false)
        ]
    );

    let images = ACME.files(ContactFolder::Images);
    assert_eq!(images.path().as_str(), "crm/contacts/1/images");
    assert_eq!(images.list().await?.rules.variants, ["thumb", "card"]);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn unknown_folders_are_not_found(_app: Application) -> laravel::Result<()> {
    let error = Folder::parse("nowhere")?.list().await.unwrap_err();
    assert!(matches!(error, Error::FolderNotFound(_)));
    Ok(())
}

#[laravel::test(app = common::create)]
async fn dynamic_folders_nest_inside_fixed_ones_and_inherit_their_rules(_app: Application) -> laravel::Result<()> {
    storage::fake("local")?;
    let images = ACME.files(ContactFolder::Images);
    let trip = images.create("Site visit").await?;
    let day = trip.create("Day 1").await?;
    assert_eq!(day.path().as_str(), "crm/contacts/1/images/Site visit/Day 1");

    let listing = images.list().await?;
    assert_eq!(listing.folders.len(), 1);
    assert!(listing.folders[0].editable);
    assert_eq!(listing.folders[0].kind, "dynamic");

    day.add_bytes("photo.png", png(8, 8)).await?;
    let error = day.add_bytes("contract.pdf", PDF).await.unwrap_err();
    assert!(matches!(error, Error::Rejected(_)), "{error}");

    let error = images.create("Site visit").await.unwrap_err();
    assert!(matches!(error, Error::Conflict(_)));
    Ok(())
}

#[laravel::test(app = common::create)]
async fn dynamic_folders_narrow_but_never_widen(_app: Application) -> laravel::Result<()> {
    storage::fake("local")?;
    let documents = ACME.files(ContactFolder::Documents);
    let pdfs = documents
        .create_with("PDFs only", Some(Rules::new().accepts([cabinet::Kind::Pdf])))
        .await?;
    pdfs.add_bytes("a.pdf", PDF).await?;
    assert!(pdfs.add_bytes("notes.txt", "hello").await.is_err());

    let wider = documents
        .create_with("Anything", Some(Rules::new().accepts([cabinet::Kind::Image])))
        .await?;
    assert!(wider.add_bytes("photo.png", png(4, 4)).await.is_err());
    Ok(())
}

#[laravel::test(app = common::create)]
async fn renaming_and_moving_a_folder_moves_everything_inside(_app: Application) -> laravel::Result<()> {
    storage::fake("local")?;
    let root = Folder::parse("projects")?;
    let mut alpha = Folder::root().create("projects").await?.create("alpha").await?;
    let notes = alpha.create("notes").await?;
    let entry = notes.add_bytes("todo.txt", "ship it").await?;

    alpha.rename("beta").await?;
    assert_eq!(alpha.path().as_str(), "projects/beta");
    let moved = cabinet::Entry::find_or_fail(&entry.id).await?;
    assert_eq!(moved.folder.as_str(), "projects/beta/notes");
    assert!(root.list().await?.folders.iter().any(|folder| folder.name == "beta"));

    let mut beta = alpha;
    let archive = Folder::root().create("archive").await?;
    beta.move_to(archive.path()).await?;
    assert_eq!(
        cabinet::Entry::find_or_fail(&entry.id).await?.folder.as_str(),
        "archive/beta/notes"
    );

    let error = beta.clone().move_to(&path("archive/beta/notes")).await.unwrap_err();
    assert!(matches!(error, Error::Conflict(_)));
    Ok(())
}

#[laravel::test(app = common::create)]
async fn fixed_and_model_folders_cannot_be_renamed_or_deleted(_app: Application) -> laravel::Result<()> {
    let mut images = ACME.files(ContactFolder::Images);
    assert!(matches!(
        images.rename("pictures").await.unwrap_err(),
        Error::FixedFolder(_)
    ));
    assert!(matches!(
        ACME.folder().delete().await.unwrap_err(),
        Error::FixedFolder(_)
    ));
    assert!(matches!(
        Folder::parse("crm")?.delete().await.unwrap_err(),
        Error::FixedFolder(_)
    ));
    Ok(())
}

#[laravel::test(app = common::create)]
async fn moving_a_folder_checks_the_rules_of_its_new_place(_app: Application) -> laravel::Result<()> {
    storage::fake("local")?;
    let mut inbox = Folder::root().create("inbox").await?;
    inbox.add_bytes("contract.pdf", PDF).await?;
    let error = inbox
        .move_to(ACME.files(ContactFolder::Images).path())
        .await
        .unwrap_err();
    assert!(matches!(error, Error::Rejected(_)), "{error}");
    Ok(())
}

#[laravel::test(app = common::create)]
async fn deleting_a_folder_deletes_its_entries_and_files(_app: Application) -> laravel::Result<()> {
    let disk = storage::fake("local")?;
    let scratch = Folder::root().create("scratch").await?;
    let entry = scratch.create("deep").await?.add_bytes("a.txt", "a").await?;
    let file = entry.file.clone().unwrap();
    disk.assert_exists(&file.path).await;

    scratch.delete().await?;
    disk.assert_missing(&file.path).await;
    assert!(cabinet::Entry::find(&entry.id).await?.is_none());
    assert!(Folder::parse("scratch")?.list().await.is_err());
    Ok(())
}

#[laravel::test(app = common::create)]
async fn code_can_add_to_folders_that_no_one_created(_app: Application) -> laravel::Result<()> {
    storage::fake("local")?;
    Folder::parse("reports/2026/q1")?
        .add_bytes("summary.txt", "fine")
        .await?;
    let root = Folder::root().list().await?;
    assert!(
        root.folders
            .iter()
            .any(|folder| folder.name == "reports" && folder.editable)
    );
    let year = Folder::parse("reports")?.list().await?;
    assert_eq!(year.folders[0].name, "2026");
    Ok(())
}

#[laravel::test(app = common::create)]
async fn paths_inside_a_folder_match_case_and_underscores_exactly(_app: Application) -> laravel::Result<()> {
    storage::fake("local")?;
    let upper = Folder::root().create("Docs").await?;
    let lower = Folder::root().create("docs").await?;
    let similar = Folder::root().create("a-b").await?;
    let kept = lower.create("inner").await?.add_bytes("kept.txt", "kept").await?;
    let also_kept = similar.create("inner").await?.add_bytes("kept.txt", "kept").await?;
    upper.create("inner").await?.add_bytes("gone.txt", "gone").await?;
    Folder::root().create("a_b").await?.delete().await?;

    upper.delete().await?;
    assert!(cabinet::Entry::find(&kept.id).await?.is_some());
    assert!(cabinet::Entry::find(&also_kept.id).await?.is_some());
    assert!(Folder::parse("docs/inner")?.list().await.is_ok());
    Ok(())
}
