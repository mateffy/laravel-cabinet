mod pictures;

use cabinet::sources::{Source, Vimeo, YouTube};
use cabinet::{Contents, Folder, HasFolderExt};
use laravel::db::seeder;
use laravel::model::create;

use crate::models::{Contact, ContactFolder};

/// Three contacts with logos, photos, documents, and videos, and the shared folders.
#[seeder(default, without_events)]
pub async fn database() -> laravel::Result<()> {
    let companies = [
        ("Acme Corp", "hello@acme.test", "Springfield", "#ff8fc8"),
        ("Globex", "info@globex.test", "Cypress Creek", "#7fd1ff"),
        ("Vandelay Industries", "art@vandelay.test", "New York", "#ffde59"),
    ];
    for (index, (name, email, city, color)) in companies.into_iter().enumerate() {
        let contact = create!(Contact {
            name,
            email,
            city,
            color
        })
        .await?;
        seed_contact(&contact, index)
            .await
            .map_err(cabinet::Error::into_laravel)?;
    }
    seed_shared().await.map_err(cabinet::Error::into_laravel)
}

async fn seed_contact(contact: &Contact, index: usize) -> cabinet::Result<()> {
    let hue = pictures::hue_of(&contact.color);
    contact
        .files(ContactFolder::Logo)
        .add_bytes("logo.png", pictures::logo(hue, index))
        .await?;

    let photos = contact.files(ContactFolder::Photos);
    photos.add_bytes("Office.jpg", pictures::landscape(hue, 1)).await?;
    photos
        .add_bytes("Team day.jpg", pictures::landscape(hue + 40.0, 2))
        .await?;
    let visit = photos.create("Site visit 2026").await?;
    for day in 1..=3 {
        visit
            .add_bytes(
                &format!("Day {day}.jpg"),
                pictures::landscape(hue + 15.0 * day as f32, day + 3),
            )
            .await?;
    }

    let documents = contact.files(ContactFolder::Documents);
    documents
        .add_bytes("Offer.pdf", pictures::pdf(&format!("Offer for {}", contact.name)))
        .await?;
    documents
        .add_bytes(
            "Contacts.csv",
            format!("name,email\n{} Sales,{}\n", contact.name, contact.email),
        )
        .await?;
    documents
        .add_bytes(
            "Notes.md",
            format!("# {}\n\nMet in {}. Follow up next week.\n", contact.name, contact.city),
        )
        .await?;

    // The demo can't reach YouTube or Vimeo from the browser's sandbox, so it names the videos.
    let videos = contact.files(ContactFolder::Videos);
    let video = match index {
        0 => Some((YouTube::NAME, "aqz-KE-bpKQ", "Big Buck Bunny (Blender Foundation)")),
        1 => Some((Vimeo::NAME, "1084537", "Big Buck Bunny on Vimeo")),
        _ => None,
    };
    if let Some((source, id, name)) = video {
        videos
            .add(Contents::External {
                source: source.to_owned(),
                id: id.to_owned(),
                name: Some(name.to_owned()),
            })
            .await?;
    }
    Ok(())
}

async fn seed_shared() -> cabinet::Result<()> {
    let brand = Folder::parse("shared/brand")?;
    brand.add_bytes("Logo light.png", pictures::logo(330.0, 0)).await?;
    brand.add_bytes("Logo dark.png", pictures::logo(210.0, 1)).await?;
    brand.add_bytes("Brand guide.pdf", pictures::pdf("Brand guide")).await?;

    let playlists = Folder::parse("shared/playlists")?;
    playlists
        .add(Contents::Url {
            url: "spotify:playlist:37i9dQZF1DXcBWIGoYBM5M".to_owned(),
            name: Some("Office playlist".to_owned()),
        })
        .await?;
    playlists
        .add(Contents::Url {
            url: "https://laravel.com/rust/docs".to_owned(),
            name: Some("Laravel Rust docs".to_owned()),
        })
        .await?;

    Folder::parse("shared/templates")?
        .add_bytes("Invoice template.md", "# Invoice\n\n| Item | Price |\n| --- | --- |\n")
        .await?;
    Ok(())
}
