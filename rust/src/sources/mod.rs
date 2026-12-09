//! Where entries come from: files on a disk, links, videos on YouTube or Vimeo, or your own.
//!
//! A source turns a URL into an ID, finds what it can about the item (a title, a thumbnail), and
//! says how to show it. Only the ID is stored, with what [`resolve`](Source::resolve) found.
//!
//! ```ignore
//! CabinetServiceProvider::new()
//!     .source(YouTube)
//!     .source(Vimeo)
//!     .source(Link::new().scheme(Scheme::new("spotify").kind(Kind::Audio)))
//! ```
//!
//! Embeds come from a source's own template, such as `https://www.youtube-nocookie.com/embed/{id}`,
//! never from what a user typed.

mod disk;
mod link;
pub mod oembed;
mod video;

use std::fmt::Debug;
use std::future::Future;
use std::sync::Arc;

use futures::future::BoxFuture;
use serde::{Deserialize, Serialize};

pub use disk::{Disk, Record};
pub use link::{Link, Scheme};
pub use video::{Vimeo, YouTube};

use crate::{Kind, Preview};

/// What a source found about an item. Every field is optional: a source does its best.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(export))]
pub struct ExternalInfo {
    /// The title, such as a video's.
    pub title: Option<String>,
    /// Who made it, such as a channel.
    pub author: Option<String>,
    /// A thumbnail image's URL.
    pub thumbnail: Option<String>,
    /// The length in seconds.
    pub duration: Option<u32>,
    /// Where to open it, such as the video's page.
    pub url: Option<String>,
}

/// A source of entries. Implement it for an API of your own, such as a video host or a 3D scan
/// service, and register it with
/// [`CabinetServiceProvider::source`](crate::CabinetServiceProvider::source).
pub trait Source: Debug + Send + Sync + 'static {
    /// The name in the database, in JSON, and in folder rules, such as `youtube`.
    const NAME: &'static str;

    /// The kind of the source's items, such as [`Kind::Video`].
    fn kind(&self, id: &str) -> Kind;

    /// The ID in a URL that a user pasted, or `None` if it isn't one of this source's.
    fn parse(&self, url: &str) -> Option<String> {
        let _ = url;
        None
    }

    /// Whether `id`, given directly, is a valid ID of this source.
    fn is_valid_id(&self, id: &str) -> bool {
        !id.is_empty() && id.len() <= 512
    }

    /// What can be found about the item. It runs when the item is added, and with
    /// `cabinet:refresh`. A failure here doesn't stop the item from being added.
    fn resolve(&self, id: &str) -> impl Future<Output = laravel::Result<ExternalInfo>> + Send {
        let _ = id;
        async { Ok(ExternalInfo::default()) }
    }

    /// How the browser shows the item.
    fn preview(&self, id: &str, info: &ExternalInfo) -> Preview;
}

/// A registered source, without its type.
pub(crate) trait DynSource: Debug + Send + Sync {
    fn name(&self) -> &'static str;
    fn kind(&self, id: &str) -> Kind;
    fn parse(&self, url: &str) -> Option<String>;
    fn is_valid_id(&self, id: &str) -> bool;
    fn resolve<'a>(&'a self, id: &'a str) -> BoxFuture<'a, laravel::Result<ExternalInfo>>;
    fn preview(&self, id: &str, info: &ExternalInfo) -> Preview;
}

impl<S: Source> DynSource for S {
    fn name(&self) -> &'static str {
        S::NAME
    }

    fn kind(&self, id: &str) -> Kind {
        Source::kind(self, id)
    }

    fn parse(&self, url: &str) -> Option<String> {
        Source::parse(self, url)
    }

    fn is_valid_id(&self, id: &str) -> bool {
        Source::is_valid_id(self, id)
    }

    fn resolve<'a>(&'a self, id: &'a str) -> BoxFuture<'a, laravel::Result<ExternalInfo>> {
        Box::pin(Source::resolve(self, id))
    }

    fn preview(&self, id: &str, info: &ExternalInfo) -> Preview {
        Source::preview(self, id, info)
    }
}

pub(crate) type SharedSource = Arc<dyn DynSource>;

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug)]
    struct Thing;

    impl Source for Thing {
        const NAME: &'static str = "thing";

        fn kind(&self, _: &str) -> Kind {
            Kind::Other
        }

        fn preview(&self, _: &str, _: &ExternalInfo) -> Preview {
            Preview::None
        }
    }

    #[test]
    fn a_source_with_the_defaults() {
        assert_eq!(<Thing as Source>::parse(&Thing, "https://example.com"), None);
        assert!(<Thing as Source>::is_valid_id(&Thing, "abc"));
        assert!(!<Thing as Source>::is_valid_id(&Thing, ""));
        assert!(!<Thing as Source>::is_valid_id(&Thing, &"a".repeat(513)));
        assert_eq!(<Thing as Source>::kind(&Thing, "x"), Kind::Other);
        assert_eq!(
            <Thing as Source>::preview(&Thing, "x", &ExternalInfo::default()),
            Preview::None
        );
        let resolved = laravel::testing::__run(<Thing as Source>::resolve(&Thing, "x")).unwrap();
        assert_eq!(resolved, ExternalInfo::default());
    }
}
