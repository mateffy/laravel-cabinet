//! Entries: files, sources, links, records, duplicates, and what happens to their files.

mod common;

use cabinet::sources::YouTube;
use cabinet::{Error, Folder, HasFolderExt, Kind, Preview};
use common::{ACME, ContactFolder, Contract, GLOBEX, PDF, SharedFolder, png};
use laravel::http::client;
use laravel::storage;
use laravel::testing::prelude::*;
use serde_json::json;

#[laravel::test(app = common::create)]
async fn files_are_stored_with_their_type_size_and_checksum(_app: Application) -> laravel::Result<()> {
    let disk = storage::fake("local")?;
    let entry = ACME.files(ContactFolder::Documents).add_bytes("offer.pdf", PDF).await?;
    let file = entry.file.clone().unwrap();
    assert_eq!(entry.kind, Kind::Pdf);
    assert_eq!(entry.source, "disk");
    assert_eq!(file.disk, "local");
    assert_eq!(file.mime, "application/pdf");
    assert_eq!(file.size, PDF.len() as u64);
    assert_eq!(file.checksum.len(), 64);
    assert_eq!(file.path, format!("cabinet/{}/original.pdf", entry.id));
    disk.assert_exists(&file.path).await;
    assert_eq!(cabinet::Entry::find_or_fail(&entry.id).await?, entry);

    let readme = Folder::parse("inbox")?.add_bytes("README", "# Hello").await?;
    assert_eq!(readme.file.unwrap().path, format!("cabinet/{}/original.bin", readme.id));
    Ok(())
}

#[laravel::test(app = common::create)]
async fn folders_refuse_what_their_rules_dont_accept(_app: Application) -> laravel::Result<()> {
    storage::fake("local")?;
    let images = ACME.files(ContactFolder::Images);
    assert!(matches!(
        images.add_bytes("offer.pdf", PDF).await.unwrap_err(),
        Error::Rejected(_)
    ));

    let documents = ACME.files(ContactFolder::Documents);
    let large = vec![b'a'; 2 * 1024 * 1024];
    let error = documents.add_bytes("big.txt", large).await.unwrap_err();
    assert_eq!(
        error.to_string(),
        "this folder accepts files of up to 1.0 MB, and this file has 2.0 MB"
    );
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_single_folder_keeps_the_newest_entry(_app: Application) -> laravel::Result<()> {
    let disk = storage::fake("local")?;
    let avatar = ACME.files(ContactFolder::Avatar);
    let first = avatar.add_bytes("one.png", png(4, 4)).await?;
    let second = avatar
        .add(cabinet::Contents::Bytes {
            name: "two.png".into(),
            bytes: png(4, 4),
        })
        .await?;
    assert_eq!(second.replaced, std::slice::from_ref(&first.id));
    assert_eq!(avatar.entries().await?.len(), 1);
    disk.assert_missing(&first.file.unwrap().path).await;
    Ok(())
}

#[laravel::test(app = common::create)]
async fn entries_rename_move_duplicate_and_reorder(_app: Application) -> laravel::Result<()> {
    storage::fake("local")?;
    let documents = ACME.files(ContactFolder::Documents);
    let mut a = documents.add_bytes("a.txt", "a").await?;
    let b = documents.add_bytes("b.txt", "b").await?;
    assert_eq!((a.position, b.position), (0, 1));

    a.rename("Alpha.txt").await?;
    assert!(a.rename("x/y").await.is_err());
    a.reposition(5).await?;
    let names: Vec<_> = documents.entries().await?.into_iter().map(|entry| entry.name).collect();
    assert_eq!(names, ["b.txt", "Alpha.txt"]);

    let copy = a.duplicate_to(GLOBEX.files(ContactFolder::Documents).path()).await?;
    assert_ne!(copy.id, a.id);
    assert_eq!(copy.name, "Alpha.txt");
    assert_ne!(copy.file.as_ref().unwrap().path, a.file.as_ref().unwrap().path);

    let mut moved = b.clone();
    assert!(moved.move_to(ACME.files(ContactFolder::Images).path()).await.is_err());
    moved.move_to(Folder::root().path()).await?;
    assert!(moved.folder.is_root());
    Ok(())
}

#[laravel::test(app = common::create)]
async fn each_entry_owns_its_bytes(_app: Application) -> laravel::Result<()> {
    let disk = storage::fake("local")?;
    let entry = ACME.files(ContactFolder::Documents).add_bytes("a.pdf", PDF).await?;
    let copy = entry
        .duplicate_to(GLOBEX.files(ContactFolder::Documents).path())
        .await?;
    let (path, copy_path) = (entry.file.clone().unwrap().path, copy.file.clone().unwrap().path);

    entry.delete().await?;
    disk.assert_missing(&path).await;
    disk.assert_exists(&copy_path).await;
    copy.delete().await?;
    disk.assert_missing(&copy_path).await;
    Ok(())
}

#[cfg(feature = "native")]
#[laravel::test(app = common::create)]
async fn duplicates_copy_the_variants_too(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("local")?;
    let images = ACME.files(ContactFolder::Images);
    let photo = images.add_bytes("photo.png", png(80, 40)).await?;
    let mut photo = cabinet::Entry::find_or_fail(&photo.id).await?;
    assert!(photo.url(common::Variant::Thumb).await?.is_some());
    app.get(format!("/cabinet/entries/{}/variants/thumb", photo.id))
        .await
        .assert_ok();
    photo = cabinet::Entry::find_or_fail(&photo.id).await?;

    let copy = photo.duplicate_to(images.path()).await?;
    let thumb = &copy.file.as_ref().unwrap().variants["thumb"];
    assert_eq!(thumb.path, format!("cabinet/{}/thumb.webp", copy.id));
    disk.assert_exists(&thumb.path).await;
    Ok(())
}

#[laravel::test(app = common::create)]
async fn duplicates_of_links_and_records_copy_the_row(_app: Application) -> laravel::Result<()> {
    storage::fake("local")?;
    let record = ACME.folder().add_record(&Contract { id: 7 }).await?;
    let copy = record.duplicate_to(GLOBEX.folder().path()).await?;
    assert_eq!(copy.record, record.record);
    assert_eq!(copy.file, None);
    assert_eq!(copy.info().title.as_deref(), Some("Contract #7"));
    Ok(())
}

#[laravel::test(app = common::create)]
async fn youtube_links_become_videos_with_a_title(_app: Application) -> laravel::Result<()> {
    let http = client::fake().with(
        "www.youtube.com/oembed*",
        json!({ "title": "Never Gonna Give You Up", "author_name": "Rick Astley", "thumbnail_url": "https://i.ytimg.com/vi/dQw4w9WgXcQ/hqdefault.jpg" }),
    );
    let videos = ACME.files(ContactFolder::Videos);
    let entry = videos.add_url("https://youtu.be/dQw4w9WgXcQ").await?;
    http.assert_sent_count(1);
    assert_eq!(entry.kind, Kind::Video);
    assert_eq!(entry.source, "youtube");
    assert_eq!(entry.name, "Never Gonna Give You Up");
    assert_eq!(entry.info().author.as_deref(), Some("Rick Astley"));
    assert_eq!(
        entry.preview().await?,
        Preview::Embed {
            url: "https://www.youtube-nocookie.com/embed/dQw4w9WgXcQ".into(),
            aspect: Some(16.0 / 9.0)
        }
    );
    let thumb = entry.url(common::Variant::Thumb).await?.unwrap();
    assert!(thumb.contains("i.ytimg.com"), "{thumb}");
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_video_is_still_added_when_youtube_does_not_answer(_app: Application) -> laravel::Result<()> {
    let _http = client::fake().with("*", client::failed_connection());
    let entry = ACME
        .files(ContactFolder::Videos)
        .add_external::<YouTube>("dQw4w9WgXcQ")
        .await?;
    assert_eq!(entry.name, "dQw4w9WgXcQ");
    assert_eq!(
        entry.info().thumbnail.as_deref(),
        Some("https://i.ytimg.com/vi/dQw4w9WgXcQ/hqdefault.jpg")
    );
    Ok(())
}

#[laravel::test(app = common::create)]
async fn sources_and_ids_are_checked(_app: Application) -> laravel::Result<()> {
    let videos = ACME.files(ContactFolder::Videos);
    assert!(matches!(
        videos.add_external::<YouTube>("nope").await.unwrap_err(),
        Error::Rejected(_)
    ));
    assert!(matches!(
        videos.add_url("https://example.com").await.unwrap_err(),
        Error::Rejected(_)
    ));
    assert!(matches!(
        Folder::root().add_url("javascript:alert(1)").await.unwrap_err(),
        Error::UnknownUrl(_)
    ));
    Ok(())
}

#[laravel::test(app = common::create)]
async fn links_store_custom_scheme_ids_without_fetching(_app: Application) -> laravel::Result<()> {
    let http = client::fake();
    let music = Folder::parse("shared")?.folder(<SharedFolder as cabinet::Folders>::segment(SharedFolder::Music));
    let track = music.add_url("spotify:track:4uLU6hMCjMI75M1A2tKUQC").await?;
    let page = music.add_url("https://example.com/playlist").await?;
    http.assert_sent_count(0);
    assert_eq!(track.kind, Kind::Audio);
    assert_eq!(track.source, "link");
    assert_eq!(track.name, "4uLU6hMCjMI75M1A2tKUQC");
    assert!(
        matches!(track.preview().await?, Preview::Embed { url, .. } if url == "https://open.spotify.com/embed/track/4uLU6hMCjMI75M1A2tKUQC")
    );
    assert_eq!(page.kind, Kind::Link);
    assert_eq!(page.name, "example.com\u{2215}playlist");
    Ok(())
}

#[laravel::test(app = common::create)]
async fn models_can_be_placed_in_folders(_app: Application) -> laravel::Result<()> {
    let entry = ACME.folder().add_record(&Contract { id: 7 }).await?;
    assert_eq!(entry.kind, Kind::Record);
    assert_eq!(entry.name, "Contract #7");
    assert_eq!(entry.url_original().await?.as_deref(), Some("/contracts/7"));
    assert!(ACME.folder().add_record(&Contract { id: 700 }).await.is_err());
    Ok(())
}

#[laravel::test(app = common::create)]
async fn the_first_entry_of_a_folder_and_its_variant_url(_app: Application) -> laravel::Result<()> {
    storage::fake("local")?;
    let avatar = ACME.files(ContactFolder::Avatar);
    assert_eq!(avatar.first_url(common::Variant::Thumb).await?, None);
    let entry = avatar.add_bytes("me.png", png(16, 16)).await?;
    let url = avatar.first_url(common::Variant::Thumb).await?.unwrap();
    #[cfg(feature = "native")]
    assert_eq!(url, format!("/cabinet/entries/{}/variants/thumb", entry.id));
    #[cfg(not(feature = "native"))]
    assert_eq!(url, format!("/cabinet/entries/{}/content", entry.id));
    Ok(())
}
