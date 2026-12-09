use cabinet::sources::{Disk, Vimeo, YouTube};
use cabinet::{Folders, HasFolder, HasReferences, Placeable, Variants};
use laravel::model::model;
use laravel::time::Timestamp;

/// A contact in the CRM. Each has a folder of its own, `contacts/{id}`, with the fixed folders in
/// `ContactFolder`.
#[model]
pub struct Contact {
    pub id: i64,
    pub name: String,
    pub email: String,
    pub city: String,
    pub color: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// The image variants of the app, defined once.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Variants)]
pub enum Variant {
    #[variant(cover(320, 320), format = Webp)]
    Thumb,
    #[variant(contain(1280, 1280), format = Webp)]
    Large,
}

/// The fixed folders of every contact.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Folders)]
pub enum ContactFolder {
    #[folder("photos", accepts = [Image], variants = [Variant::Thumb, Variant::Large])]
    Photos,
    #[folder("documents", accepts = [Pdf, Document, Spreadsheet, Text], max_megabytes = 10)]
    Documents,
    #[folder("videos", accepts = [Video], sources = [Disk, YouTube, Vimeo])]
    Videos,
    #[folder("logo", accepts = [Image], single, variants = [Variant::Thumb])]
    Logo,
}

/// Folders of the whole company, at `shared/`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Folders)]
pub enum SharedFolder {
    #[folder("brand", label = "Brand assets", accepts = [Image, Pdf], variants = [Variant::Thumb, Variant::Large])]
    Brand,
    #[folder("playlists", accepts = [Audio, Link])]
    Playlists,
    Templates,
}

/// The roles of a contact, for the end-to-end test of the reference API.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, cabinet::References)]
pub enum ContactRef {
    #[reference("logo", one, accepts = [Image])]
    Logo,
    #[reference("contract", one, accepts = [Pdf], on_delete = Restrict)]
    Contract,
}

impl HasReferences for Contact {
    type References = ContactRef;
}

impl Placeable for Contact {
    const TYPE: &'static str = "contact";

    fn record_key(&self) -> String {
        self.id.to_string()
    }

    fn record_title(&self) -> String {
        self.name.clone()
    }

    fn record_url(&self) -> Option<String> {
        Some(format!("/contacts/{}", self.id))
    }

    async fn find_record(key: &str) -> laravel::Result<Option<Self>> {
        match key.parse::<i64>() {
            Ok(id) => Contact::find(id).await,
            Err(_) => Ok(None),
        }
    }
}

impl HasFolder for Contact {
    type Folders = ContactFolder;
    const BASE: &'static str = "contacts";

    fn folder_key(&self) -> String {
        self.id.to_string()
    }

    fn folder_label(&self) -> String {
        self.name.clone()
    }

    async fn find_for_folder(key: &str) -> laravel::Result<Option<Self>> {
        match key.parse::<i64>() {
            Ok(id) => Contact::find(id).await,
            Err(_) => Ok(None),
        }
    }

    async fn list_for_folder() -> laravel::Result<Vec<Self>> {
        Contact::query().order_by(Contact::name).get().await
    }
}
