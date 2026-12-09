//! The test app: two contacts with fixed folders, shared fixed folders, typed variants, YouTube,
//! links with a `spotify` scheme, and contracts that can be placed in folders.
//!
//! `CABINET_TEST_DATABASE` selects the database; by default, a SQLite file in the Cargo target
//! directory. In CI: `postgres://postgres@127.0.0.1:5432/cabinet_test` or
//! `mysql://root:secret@127.0.0.1:33306/cabinet_test`.

#![allow(dead_code, reason = "each test crate uses a different subset of these helpers")]
#![allow(
    clippy::unused_async,
    clippy::unused_async_trait_impl,
    reason = "the test models answer from memory; the traits are async"
)]
#![allow(
    clippy::cast_possible_truncation,
    clippy::trivially_copy_pass_by_ref,
    reason = "the PNG writer for tests packs sizes and colors into bytes"
)]

use cabinet::sources::{Link, Scheme, YouTube};
use cabinet::{Action, Authorizer, CabinetServiceProvider, HasFolder, Kind, Placeable, Target};
use futures::future::BoxFuture;
use laravel::foundation::ApplicationBuilder;
use laravel::http::Request;
use laravel::testing::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, cabinet::Variants)]
pub(crate) enum Variant {
    #[variant(cover(64, 64), format = Webp)]
    Thumb,
    #[variant(contain(200, 200), format = Jpeg, quality = 70)]
    Card,
    #[variant(width(400), name = "wide")]
    Large,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, cabinet::Folders)]
pub(crate) enum ContactFolder {
    #[folder("images", accepts = [Image], variants = [Variant::Thumb, Variant::Card])]
    Images,
    #[folder("documents", label = "Contracts & letters", accepts = [Pdf, Document, Text], max_megabytes = 1)]
    Documents,
    #[folder("videos", accepts = [Video], sources = [YouTube])]
    Videos,
    #[folder("avatar", accepts = [Image], single)]
    Avatar,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, cabinet::Folders)]
pub(crate) enum SharedFolder {
    Templates,
    #[folder("music", accepts = [Audio, Link])]
    Music,
}

/// A contact. The test app has two, without a table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Contact {
    pub id: i64,
    pub name: &'static str,
}

pub(crate) const ACME: Contact = Contact {
    id: 1,
    name: "Acme Corp",
};
pub(crate) const GLOBEX: Contact = Contact { id: 2, name: "Globex" };

impl HasFolder for Contact {
    type Folders = ContactFolder;
    const BASE: &'static str = "crm/contacts";

    fn folder_key(&self) -> String {
        self.id.to_string()
    }

    fn folder_label(&self) -> String {
        self.name.to_owned()
    }

    async fn find_for_folder(key: &str) -> laravel::Result<Option<Self>> {
        Ok([ACME, GLOBEX].into_iter().find(|contact| contact.id.to_string() == key))
    }

    async fn list_for_folder() -> laravel::Result<Vec<Self>> {
        Ok(vec![ACME, GLOBEX])
    }
}

/// A contract, placeable in folders.
#[derive(Debug, Clone)]
pub(crate) struct Contract {
    pub id: i64,
}

impl Placeable for Contract {
    const TYPE: &'static str = "contract";

    fn record_key(&self) -> String {
        self.id.to_string()
    }

    fn record_title(&self) -> String {
        format!("Contract #{}", self.id)
    }

    fn record_url(&self) -> Option<String> {
        Some(format!("/contracts/{}", self.id))
    }

    async fn find_record(key: &str) -> laravel::Result<Option<Self>> {
        Ok(key.parse().ok().filter(|id| *id < 100).map(|id| Self { id }))
    }
}

/// Allows everything but the folder `secret` and what is in it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct TestAuthorizer;

impl Authorizer for TestAuthorizer {
    fn authorize<'a>(&'a self, _: &'a Request, action: Action, target: Target) -> BoxFuture<'a, laravel::Result<bool>> {
        Box::pin(async move {
            let _ = action;
            Ok(target.folder.segments().next() != Some("secret"))
        })
    }
}

pub(crate) fn spotify() -> Link {
    Link::new().scheme(Scheme::new("spotify").kind(Kind::Audio).embed(|uri| {
        let id = uri.rsplit([':', '/']).next()?;
        Some(format!("https://open.spotify.com/embed/track/{id}"))
    }))
}

pub(crate) fn provider() -> CabinetServiceProvider {
    let provider = CabinetServiceProvider::new()
        .variants::<Variant>()
        .model::<Contact>()
        .fixed::<SharedFolder>("shared")
        .source(YouTube)
        .source(spotify())
        .record::<Contract>()
        .authorize(TestAuthorizer);
    #[cfg(feature = "native")]
    let provider = provider.transformer(cabinet::transform::Native::new());
    provider
}

fn database() -> String {
    std::env::var("CABINET_TEST_DATABASE").unwrap_or_else(|_| {
        let directory = format!("{}/laravel-cabinet", env!("CARGO_TARGET_TMPDIR"));
        std::fs::create_dir_all(&directory).unwrap();
        format!("sqlite://{directory}/cabinet.sqlite?mode=rwc")
    })
}

pub(crate) fn configure() -> ApplicationBuilder {
    configure_with(provider())
}

pub(crate) fn configure_with(provider: CabinetServiceProvider) -> ApplicationBuilder {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_env("DATABASE_URL", database())
        .with_providers(move |providers| {
            providers.add(provider);
        })
        .refresh_database()
}

pub(crate) fn create() -> Application {
    configure().create()
}

/// A PNG of `width` × `height`.
pub(crate) fn png(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = Vec::new();
    let encoder = png_encoder::Encoder { width, height };
    encoder.write(&mut bytes);
    bytes
}

/// A minimal PNG writer for tests, so they don't need the `native` feature.
mod png_encoder {
    pub(crate) struct Encoder {
        pub(crate) width: u32,
        pub(crate) height: u32,
    }

    impl Encoder {
        pub(crate) fn write(&self, out: &mut Vec<u8>) {
            out.extend_from_slice(b"\x89PNG\r\n\x1a\n");
            let mut header = Vec::new();
            header.extend_from_slice(&self.width.to_be_bytes());
            header.extend_from_slice(&self.height.to_be_bytes());
            header.extend_from_slice(&[8, 2, 0, 0, 0]);
            chunk(out, b"IHDR", &header);
            let row = 1 + self.width as usize * 3;
            let mut raw = Vec::with_capacity(row * self.height as usize);
            for y in 0..self.height {
                raw.push(0);
                for x in 0..self.width {
                    raw.extend_from_slice(&[(x * 7) as u8, (y * 5) as u8, 120]);
                }
            }
            chunk(out, b"IDAT", &zlib_store(&raw));
            chunk(out, b"IEND", &[]);
        }
    }

    fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let mut crc_input = kind.to_vec();
        crc_input.extend_from_slice(data);
        out.extend_from_slice(kind);
        out.extend_from_slice(data);
        out.extend_from_slice(&crc32(&crc_input).to_be_bytes());
    }

    fn zlib_store(data: &[u8]) -> Vec<u8> {
        let mut out = vec![0x78, 0x01];
        let blocks: Vec<&[u8]> = data.chunks(65_535).collect();
        for (index, block) in blocks.iter().enumerate() {
            out.push(u8::from(index == blocks.len() - 1));
            let length = block.len() as u16;
            out.extend_from_slice(&length.to_le_bytes());
            out.extend_from_slice(&(!length).to_le_bytes());
            out.extend_from_slice(block);
        }
        let (mut a, mut b) = (1u32, 0u32);
        for byte in data {
            a = (a + u32::from(*byte)) % 65_521;
            b = (b + a) % 65_521;
        }
        out.extend_from_slice(&((b << 16) | a).to_be_bytes());
        out
    }

    fn crc32(data: &[u8]) -> u32 {
        let mut crc = 0xffff_ffffu32;
        for byte in data {
            crc ^= u32::from(*byte);
            for _ in 0..8 {
                crc = if crc & 1 == 1 {
                    (crc >> 1) ^ 0xedb8_8320
                } else {
                    crc >> 1
                };
            }
        }
        !crc
    }
}

pub(crate) const PDF: &[u8] = b"%PDF-1.4\n1 0 obj << >> endobj\ntrailer << >>\n%%EOF\n";
