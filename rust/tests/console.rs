//! The `cabinet:*` commands, run through the application's console.

mod common;

use cabinet::HasFolderExt;
use cabinet::HasReferencesExt;
use cabinet::sources::{Source, YouTube};
use common::{ACME, ContactFolder, Contract, Listing, ListingRef, PDF, png};
use laravel::db::{col, values};
use laravel::http::client;
use laravel::storage;
use laravel::testing::prelude::*;
use serde_json::json;

/// The `entries` table, for a row that a test makes inconsistent on purpose.
use cabinet::tables::{ENTRIES, table};

#[laravel::test(app = common::create)]
async fn makes_the_variants_of_every_image(app: Application) -> laravel::Result<()> {
    #[cfg(feature = "native")]
    {
        let _disk = storage::fake("local")?;
        ACME.files(ContactFolder::Images)
            .add_bytes("photo.png", png(120, 60))
            .await?;
        app.command("cabinet:variants")
            .await
            .assert_successful()
            .assert_error_output_contains("variants are ready");

        // `--variant` names one, and `--fresh` makes it again.
        app.command("cabinet:variants --variant thumb --fresh")
            .await
            .assert_successful()
            .assert_error_output_contains("variants are ready");

        app.command("cabinet:variants --variant huge").await.assert_failed();
    }
    Ok(())
}

#[laravel::test(app = common::create)]
async fn refreshes_the_entries_of_sources(app: Application) -> laravel::Result<()> {
    storage::fake("local")?;
    let http = client::fake().with("youtube.com/oembed*", json!({ "title": "A new title" }));
    let placed = ACME.folder().add_record(&Contract { id: 7 }).await?;
    let video = ACME
        .files(ContactFolder::Videos)
        .add(cabinet::Contents::External {
            source: YouTube::NAME.to_owned(),
            id: "dQw4w9WgXcQ".to_owned(),
            name: None,
        })
        .await?
        .entry;

    app.command("cabinet:refresh")
        .await
        .assert_successful()
        .assert_error_output_contains("entries are up to date");
    http.assert_sent(|request| request.url().contains("youtube.com/oembed"));

    // A record whose model no longer exists, and an entry whose source is gone, are left alone.
    table(ENTRIES)
        .filter(col("id").eq(placed.id.as_str()))
        .update(values! { record_key: "700" })
        .await?;
    table(ENTRIES)
        .filter(col("id").eq(video.id.as_str()))
        .update(values! { source: "gone" })
        .await?;
    assert!(!cabinet::Entry::find_or_fail(&placed.id).await?.refresh().await?);
    assert!(!cabinet::Entry::find_or_fail(&video.id).await?.refresh().await?);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn syncs_without_connections(app: Application) -> laravel::Result<()> {
    app.command("cabinet:sync")
        .await
        .assert_successful()
        .assert_error_output_contains("0 connections synced");
    Ok(())
}

#[laravel::test(app = common::create)]
async fn cleans_the_references_of_missing_models(app: Application) -> laravel::Result<()> {
    storage::fake("local")?;
    let entry = ACME.files(ContactFolder::Documents).add_bytes("offer.pdf", PDF).await?;
    let gone = Listing { id: 999 };
    gone.references(ListingRef::Contract).attach(&entry).await?;
    assert_eq!(entry.references().await?.len(), 1);

    // `--dry-run` lists them without removing anything.
    app.command("cabinet:clean --dry-run")
        .await
        .assert_successful()
        .assert_output_contains("listing 999")
        .assert_error_output_contains("would lose");
    assert_eq!(entry.references().await?.len(), 1);

    app.command("cabinet:clean")
        .await
        .assert_successful()
        .assert_error_output_contains("lost");
    assert_eq!(entry.references().await?.len(), 0);
    Ok(())
}
