//! References: roles, attaching, syncing, rules, deleting entries and models, and `cabinet:clean`.

mod common;

use cabinet::{Error, Folder, HasFolderExt, HasReferencesExt, References, Role};
use common::{ACME, ContactFolder, Listing, ListingRef, PDF, png};
use laravel::storage;
use laravel::testing::prelude::*;

async fn image(name: &str) -> laravel::Result<cabinet::Entry> {
    Ok(ACME.files(ContactFolder::Images).add_bytes(name, png(8, 8)).await?)
}

#[test]
fn roles_have_names_and_rules() {
    assert_eq!(ListingRef::all().len(), 3);
    assert_eq!(ListingRef::Cover.name(), "cover");
    let cover = ListingRef::Cover.role();
    assert!(cover.one);
    assert_eq!(cover.rules.accepts, [cabinet::Kind::Image]);
    assert_eq!(
        ListingRef::Gallery.role(),
        Role::many().accepts([cabinet::Kind::Image]).max(3)
    );
    assert_eq!(ListingRef::Contract.role().on_delete, cabinet::OnDelete::Restrict);
}

#[laravel::test(app = common::create)]
async fn a_one_role_replaces_its_entry(_app: Application) -> laravel::Result<()> {
    storage::fake("local")?;
    let listing = Listing { id: 1 };
    let (first, second) = (image("a.png").await?, image("b.png").await?);
    let cover = listing.references(ListingRef::Cover);
    let error = cover.sync(&[&first.id, &second.id]).await.unwrap_err();
    assert_eq!(error.to_string(), "the role cover holds one entry");
    cover.attach(&first).await?;
    cover.attach(&second).await?;
    assert_eq!(cover.ids().await?, [second.id.as_str()]);
    assert_eq!(cover.first().await?.map(|entry| entry.id), Some(second.id));
    assert_eq!(first.references().await?.len(), 0);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_list_role_keeps_its_order_and_its_limit(_app: Application) -> laravel::Result<()> {
    storage::fake("local")?;
    let gallery = Listing { id: 1 }.references(ListingRef::Gallery);
    let (a, b, c, d) = (
        image("a.png").await?,
        image("b.png").await?,
        image("c.png").await?,
        image("d.png").await?,
    );
    gallery.attach(&a).await?;
    gallery.attach(&b).await?;
    gallery.attach(&a).await?;
    assert_eq!(gallery.ids().await?, [a.id.as_str(), b.id.as_str()]);

    gallery.sync(&[c.id.clone(), a.id.clone(), c.id.clone()]).await?;
    let names: Vec<_> = gallery.entries().await?.into_iter().map(|entry| entry.name).collect();
    assert_eq!(names, ["c.png", "a.png"]);
    assert_eq!(b.references().await?.len(), 0);

    let error = gallery
        .sync(&[a.id.clone(), b.id.clone(), c.id.clone(), d.id.clone()])
        .await
        .unwrap_err();
    assert_eq!(error.to_string(), "the role gallery holds at most 3 entries");
    assert!(matches!(
        gallery.sync(&["01jfnoentry0000000000000000"]).await.unwrap_err(),
        Error::EntryNotFound(_)
    ));

    gallery.detach(&c).await?;
    assert_eq!(gallery.ids().await?, [a.id.as_str()]);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn roles_check_their_rules_with_the_folder_messages(_app: Application) -> laravel::Result<()> {
    storage::fake("local")?;
    let pdf = ACME.files(ContactFolder::Documents).add_bytes("offer.pdf", PDF).await?;
    let error = Listing { id: 1 }
        .references(ListingRef::Cover)
        .attach(&pdf)
        .await
        .unwrap_err();
    assert_eq!(error.to_string(), "this folder accepts image, not pdf");
    Ok(())
}

#[laravel::test(app = common::create)]
async fn deleting_an_entry_removes_detach_references_and_refuses_restrict_ones(
    _app: Application,
) -> laravel::Result<()> {
    storage::fake("local")?;
    let listing = Listing { id: 3 };
    let photo = image("a.png").await?;
    listing.references(ListingRef::Gallery).attach(&photo).await?;
    let used = photo.references().await?;
    assert_eq!(
        (used[0].model_type.as_str(), used[0].role.as_str()),
        ("listing", "gallery")
    );
    photo.delete().await?;
    assert_eq!(listing.references(ListingRef::Gallery).ids().await?.len(), 0);

    let folder = Folder::root().create("leases").await?;
    let pdf = folder.add_bytes("lease.pdf", PDF).await?;
    listing.references(ListingRef::Contract).attach(&pdf).await?;
    let error = pdf.clone().delete().await.unwrap_err();
    assert!(matches!(error, Error::Conflict(_)));
    assert_eq!(error.to_string(), "this entry is used by Listing #3 as contract");
    assert!(folder.clone().delete().await.is_err());
    assert!(cabinet::Entry::find(&pdf.id).await?.is_some());

    listing.references_clear().await?;
    pdf.delete().await?;
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_reference_of_a_model_that_is_gone_does_not_restrict(_app: Application) -> laravel::Result<()> {
    storage::fake("local")?;
    let pdf = Folder::root().add_bytes("old.pdf", PDF).await?;
    Listing { id: 99 }.references(ListingRef::Contract).attach(&pdf).await?;
    pdf.delete().await?;
    Ok(())
}

#[laravel::test(app = common::create)]
async fn clean_removes_the_references_of_models_that_are_gone(app: Application) -> laravel::Result<()> {
    storage::fake("local")?;
    let photo = image("a.png").await?;
    Listing { id: 5 }.references(ListingRef::Gallery).attach(&photo).await?;
    Listing { id: 77 }
        .references(ListingRef::Gallery)
        .attach(&photo)
        .await?;

    app.command("cabinet:clean --dry-run")
        .await
        .assert_successful()
        .assert_output_contains("listing 77");
    assert_eq!(photo.references().await?.len(), 2);
    app.command("cabinet:clean").await.assert_successful();
    let left: Vec<_> = photo
        .references()
        .await?
        .into_iter()
        .map(|reference| reference.model_key)
        .collect();
    assert_eq!(left, ["5"]);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_role_of_nothing_has_no_first_url(_app: Application) -> laravel::Result<()> {
    storage::fake("local")?;
    let listing = Listing { id: 1 };
    assert!(
        listing
            .references(ListingRef::Cover)
            .first_url(common::Variant::Thumb)
            .await?
            .is_none()
    );
    let cover = image("cover.png").await?;
    listing.references(ListingRef::Cover).attach(&cover).await?;
    let url = listing
        .references(ListingRef::Cover)
        .first_url(common::Variant::Thumb)
        .await?
        .unwrap();
    assert_eq!(url, format!("/cabinet/entries/{}/variants/thumb", cover.id));
    Ok(())
}
