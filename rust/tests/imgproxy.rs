//! The API when variants are made by a URL service instead of in the app.

mod common;

use cabinet::sources::{Source, YouTube};
use cabinet::{CabinetServiceProvider, HasFolderExt};
use common::{ACME, ContactFolder, Contract, png};
use laravel::http::client;
use laravel::storage;
use laravel::testing::prelude::*;
use serde_json::json;

fn provider() -> CabinetServiceProvider {
    CabinetServiceProvider::new()
        .variants::<common::Variant>()
        .model::<common::Contact>()
        .fixed::<common::SharedFolder>("shared")
        .source(YouTube)
        .record::<Contract>()
        .references::<common::Listing>()
        .connector(common::Fake)
        .connector(common::FakePath)
        .authorize(common::TestAuthorizer)
}

fn app() -> Application {
    common::configure_with(provider())
        .with_env("CABINET_IMGPROXY_URL", "https://img.example.com")
        .create()
}

#[laravel::test(app = app)]
async fn images_get_variant_urls_from_the_service(app: Application) -> laravel::Result<()> {
    storage::fake("local")?;
    let photo = ACME
        .files(ContactFolder::Images)
        .add_bytes("photo.png", png(120, 60))
        .await?;
    let data = photo.data().await?;
    for variant in ["thumb", "card", "wide"] {
        let url = &data.variants[variant];
        assert!(url.starts_with("https://img.example.com/insecure/"), "{url}");
    }
    app.get(format!("/cabinet/entries/{}/variants/thumb", photo.id))
        .await
        .assert_redirect_contains("img.example.com");
    Ok(())
}

#[laravel::test(app = app)]
async fn a_remote_thumbnail_is_a_variant_but_a_link_has_none(_app: Application) -> laravel::Result<()> {
    storage::fake("local")?;
    let _http = client::fake().with(
        "youtube.com/oembed*",
        json!({ "title": "A video", "thumbnail_url": "https://i.ytimg.com/vi/dQw4w9WgXcQ/hq.jpg" }),
    );
    let video = ACME
        .files(ContactFolder::Videos)
        .add(cabinet::Contents::External {
            source: YouTube::NAME.to_owned(),
            id: "dQw4w9WgXcQ".to_owned(),
            name: None,
        })
        .await?
        .entry;
    let data = video.data().await?;
    assert!(
        data.variants["thumb"].starts_with("https://img.example.com/insecure/"),
        "{:?}",
        data.variants
    );

    let link = ACME.folder().add_url("https://example.com/page").await?;
    assert!(link.data().await?.variants.is_empty());
    Ok(())
}

#[laravel::test(app = app)]
async fn a_record_previews_as_a_link(_app: Application) -> laravel::Result<()> {
    storage::fake("local")?;
    let record = ACME.folder().add_record(&Contract { id: 7 }).await?;
    assert_eq!(
        record.data().await?.preview,
        cabinet::Preview::Link {
            url: "/contracts/7".to_owned()
        }
    );
    Ok(())
}
