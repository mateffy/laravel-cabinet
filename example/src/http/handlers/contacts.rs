use cabinet::HasFolderExt;
use laravel::inertia::{self, Page, props};
use serde::Serialize;

use crate::models::{Contact, ContactFolder, Variant};

#[derive(Serialize)]
struct ContactCard {
    id: i64,
    name: String,
    email: String,
    city: String,
    color: String,
    logo: Option<String>,
    files: usize,
}

pub async fn index() -> laravel::Result<Page> {
    let mut cards = Vec::new();
    for contact in Contact::query().order_by(Contact::name).get().await? {
        cards.push(card(contact).await?);
    }

    Ok(inertia::render("Contacts", props! { contacts => cards }))
}

pub async fn show(contact: Contact) -> laravel::Result<Page> {
    let folder = contact.folder().path().to_string();
    let contact = card(contact).await?;

    Ok(inertia::render("Contact", props! { contact, folder }))
}

async fn card(contact: Contact) -> laravel::Result<ContactCard> {
    let logo = contact
        .files(ContactFolder::Logo)
        .first_url(Variant::Thumb)
        .await
        .map_err(cabinet::Error::into_laravel)?;
    let mut files = 0;
    for folder in [ContactFolder::Photos, ContactFolder::Documents, ContactFolder::Videos] {
        files += contact
            .files(folder)
            .entries()
            .await
            .map_err(cabinet::Error::into_laravel)?
            .len();
    }

    Ok(ContactCard {
        id: contact.id,
        name: contact.name,
        email: contact.email,
        city: contact.city,
        color: contact.color,
        logo,
        files,
    })
}
