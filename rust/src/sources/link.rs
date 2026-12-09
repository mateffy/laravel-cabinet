use std::fmt;
use std::sync::Arc;

use url::Url;

use super::{ExternalInfo, Source};
use crate::{Kind, Preview};

/// Links: a web page, or an ID in another app, such as `spotify:track:4uLU6hMCjMI75M1A2tKUQC` or
/// `spotify://track/4uLU6hMCjMI75M1A2tKUQC`. Only the URI is stored; nothing has to be reachable.
///
/// `http` and `https` are allowed. Allow other schemes with [`Link::scheme`]; a URI with a scheme
/// that isn't allowed, such as `javascript:`, is refused. Link never fetches the URI.
///
/// ```ignore
/// Link::new().scheme(
///     Scheme::new("spotify")
///         .kind(Kind::Audio)
///         .embed(|uri| spotify_id(uri).map(|id| format!("https://open.spotify.com/embed/track/{id}"))),
/// )
/// ```
#[derive(Clone)]
pub struct Link {
    web: bool,
    schemes: Vec<Scheme>,
}

/// A scheme that [`Link`] allows, with its kind and an optional embed.
#[derive(Clone)]
pub struct Scheme {
    name: String,
    kind: Kind,
    embed: Option<UriFn>,
    open: Option<UriFn>,
}

type UriFn = Arc<dyn Fn(&str) -> Option<String> + Send + Sync>;

/// The longest URI a link stores.
const MAX_URI: usize = 512;

impl Link {
    /// Links with `http` and `https` URLs.
    pub fn new() -> Self {
        Self {
            web: true,
            schemes: Vec::new(),
        }
    }

    /// Links only with the schemes added with [`scheme`](Self::scheme), not web pages.
    #[must_use]
    pub fn without_web(mut self) -> Self {
        self.web = false;
        self
    }

    /// Allows URIs with `scheme`, such as `spotify:…` or `figma://…`.
    #[must_use]
    pub fn scheme(mut self, scheme: Scheme) -> Self {
        self.schemes.push(scheme);
        self
    }

    fn scheme_of(&self, uri: &str) -> Option<&Scheme> {
        let name = uri.split_once(':')?.0.to_ascii_lowercase();
        self.schemes.iter().find(|scheme| scheme.name == name)
    }

    fn is_web(&self, uri: &str) -> bool {
        self.web
            && Url::parse(uri).is_ok_and(|url| matches!(url.scheme(), "http" | "https") && url.host_str().is_some())
    }
}

impl Default for Link {
    fn default() -> Self {
        Self::new()
    }
}

impl Scheme {
    /// A scheme, such as `spotify`. Its links are of the kind [`Kind::Link`] unless
    /// [`kind`](Self::kind) says otherwise.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into().to_ascii_lowercase(),
            kind: Kind::Link,
            embed: None,
            open: None,
        }
    }

    /// The kind of this scheme's links, such as [`Kind::Audio`] for music.
    #[must_use]
    pub fn kind(mut self, kind: Kind) -> Self {
        self.kind = kind;
        self
    }

    /// The `https` URL of an embed for a URI, such as a player. Return `None` for URIs without one.
    #[must_use]
    pub fn embed(mut self, embed: impl Fn(&str) -> Option<String> + Send + Sync + 'static) -> Self {
        self.embed = Some(Arc::new(embed));
        self
    }

    /// The URL to open a URI with, if not the URI itself, such as the web page of a track.
    #[must_use]
    pub fn open(mut self, open: impl Fn(&str) -> Option<String> + Send + Sync + 'static) -> Self {
        self.open = Some(Arc::new(open));
        self
    }
}

impl Source for Link {
    const NAME: &'static str = "link";

    fn kind(&self, id: &str) -> Kind {
        self.scheme_of(id).map_or(Kind::Link, |scheme| scheme.kind)
    }

    fn parse(&self, url: &str) -> Option<String> {
        let uri = url.trim();
        self.is_valid_id(uri).then(|| uri.to_owned())
    }

    fn is_valid_id(&self, id: &str) -> bool {
        if id.is_empty() || id.len() > MAX_URI || id.chars().any(|c| c.is_control() || c.is_whitespace()) {
            return false;
        }
        self.is_web(id)
            || (self.scheme_of(id).is_some() && id.split_once(':').is_some_and(|(_, rest)| !rest.is_empty()))
    }

    fn resolve(&self, id: &str) -> impl Future<Output = laravel::Result<ExternalInfo>> + Send {
        let title = title_of(id);
        let url = self.open_url(id);
        async move {
            Ok(ExternalInfo {
                title,
                url,
                ..ExternalInfo::default()
            })
        }
    }

    fn preview(&self, id: &str, _info: &ExternalInfo) -> Preview {
        let embed = self
            .scheme_of(id)
            .and_then(|scheme| scheme.embed.as_ref())
            .and_then(|embed| embed(id))
            .filter(|url| url.starts_with("https://"));
        match embed {
            Some(url) => Preview::Embed { url, aspect: None },
            None => self.open_url(id).map_or(Preview::None, |url| Preview::Link { url }),
        }
    }
}

impl Link {
    fn open_url(&self, id: &str) -> Option<String> {
        if self.is_web(id) {
            return Some(id.to_owned());
        }
        let scheme = self.scheme_of(id)?;
        match &scheme.open {
            Some(open) => open(id),
            None => Some(id.to_owned()),
        }
    }
}

/// A title for a link that nobody named: the host and path of a web page, or the URI's last part.
fn title_of(uri: &str) -> Option<String> {
    if let Ok(url) = Url::parse(uri)
        && matches!(url.scheme(), "http" | "https")
        && let Some(host) = url.host_str()
    {
        let path = url.path().trim_end_matches('/');
        return Some(format!("{}{path}", host.trim_start_matches("www.")));
    }
    let rest = uri.split_once(':')?.1.trim_start_matches('/');
    rest.rsplit([':', '/']).find(|part| !part.is_empty()).map(str::to_owned)
}

impl fmt::Debug for Link {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Link")
            .field("web", &self.web)
            .field("schemes", &self.schemes)
            .finish()
    }
}

impl fmt::Debug for Scheme {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Scheme")
            .field("name", &self.name)
            .field("kind", &self.kind)
            .field("embed", &self.embed.is_some())
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spotify() -> Link {
        Link::new().scheme(Scheme::new("spotify").kind(Kind::Audio).embed(|uri| {
            let id = uri.rsplit([':', '/']).next()?;
            Some(format!("https://open.spotify.com/embed/track/{id}"))
        }))
    }

    #[test]
    fn web_links_and_allowed_schemes_only() {
        let link = spotify();
        assert_eq!(
            link.parse(" https://example.com/a "),
            Some("https://example.com/a".to_owned())
        );
        assert!(link.parse("spotify:track:4uLU6hMCjMI75M1A2tKUQC").is_some());
        assert!(link.parse("spotify://track/4uLU6hMCjMI75M1A2tKUQC").is_some());
        assert!(link.parse("javascript:alert(1)").is_none());
        assert!(link.parse("spotify:").is_none());
        assert!(link.parse("figma://file/1").is_none());
        assert!(link.parse("https://exa mple.com").is_none());
        assert!(Link::new().without_web().parse("https://example.com").is_none());
    }

    #[test]
    fn custom_schemes_have_their_kind_and_embed() {
        let link = spotify();
        let id = "spotify:track:4uLU6hMCjMI75M1A2tKUQC";
        assert_eq!(Source::kind(&link, id), Kind::Audio);
        assert_eq!(
            Source::preview(&link, id, &ExternalInfo::default()),
            Preview::Embed {
                url: "https://open.spotify.com/embed/track/4uLU6hMCjMI75M1A2tKUQC".to_owned(),
                aspect: None
            }
        );
        assert_eq!(Source::kind(&link, "https://example.com"), Kind::Link);
    }

    #[test]
    fn titles_without_fetching() {
        assert_eq!(
            title_of("https://www.example.com/docs/"),
            Some("example.com/docs".to_owned())
        );
        assert_eq!(title_of("spotify:track:abc"), Some("abc".to_owned()));
        assert_eq!(title_of("spotify://track/abc"), Some("abc".to_owned()));
        assert_eq!(title_of("not a uri"), None);
    }

    #[test]
    fn schemes_open_and_name_themselves() {
        let link = Link::new()
            .scheme(
                Scheme::new("Spotify")
                    .open(|uri| Some(format!("https://open.spotify.com/{}", uri.rsplit(':').next()?))),
            )
            .scheme(Scheme::new("plain"));
        assert_eq!(
            link.open_url("SPOTIFY:track:x"),
            Some("https://open.spotify.com/x".to_owned())
        );
        assert_eq!(link.open_url("plain:id"), Some("plain:id".to_owned()));
        assert_eq!(
            link.open_url("https://example.com/x"),
            Some("https://example.com/x".to_owned())
        );
        assert_eq!(link.open_url("unknown:x"), None);
        assert!(!link.is_web("spotify:track:x"));
        assert!(!Link::new().without_web().is_web("https://example.com"));
        assert_eq!(
            Source::preview(&link, "plain:id", &ExternalInfo::default()),
            Preview::Link {
                url: "plain:id".to_owned()
            }
        );
        let closed = Link::new().without_web().scheme(Scheme::new("x").open(|_| None));
        assert_eq!(Source::preview(&closed, "x:y", &ExternalInfo::default()), Preview::None);
    }

    #[test]
    fn debug_names_the_schemes() {
        let link = spotify();
        let text = format!("{link:?}");
        assert!(text.contains("web: true") && text.contains("spotify"), "{text}");
        let text = format!("{:?}", Scheme::new("spotify").embed(|_| None));
        assert!(
            text.contains("name: \"spotify\"") && text.contains("embed: true"),
            "{text}"
        );
        assert_eq!(Link::default().schemes.len(), 0);
    }
}
