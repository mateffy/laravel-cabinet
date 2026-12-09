use url::Url;

use super::{ExternalInfo, Source, oembed};
use crate::{Kind, Preview};

/// Videos on YouTube, by their 11-character ID. Recognizes `youtube.com/watch?v=…`,
/// `youtu.be/…`, `/shorts/…`, `/embed/…`, and `/live/…` links. It asks YouTube's oEmbed endpoint
/// for the title, which needs no API key, and embeds with `youtube-nocookie.com`.
#[derive(Debug, Clone, Copy, Default)]
pub struct YouTube;

impl Source for YouTube {
    const NAME: &'static str = "youtube";

    fn kind(&self, _id: &str) -> Kind {
        Kind::Video
    }

    fn parse(&self, url: &str) -> Option<String> {
        let url = Url::parse(url.trim()).ok()?;
        if !matches!(url.scheme(), "http" | "https") {
            return None;
        }
        let host = url.host_str()?.trim_start_matches("www.").trim_start_matches("m.");
        let mut segments = url.path_segments()?.filter(|segment| !segment.is_empty());
        let id = match host {
            "youtu.be" => segments.next()?.to_owned(),
            "youtube.com" | "youtube-nocookie.com" | "music.youtube.com" => match segments.next()? {
                "watch" => url.query_pairs().find(|(key, _)| key == "v")?.1.into_owned(),
                "shorts" | "embed" | "live" | "v" => segments.next()?.to_owned(),
                _ => return None,
            },
            _ => return None,
        };
        self.is_valid_id(&id).then_some(id)
    }

    fn is_valid_id(&self, id: &str) -> bool {
        id.len() == 11 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    }

    async fn resolve(&self, id: &str) -> laravel::Result<ExternalInfo> {
        let mut info = oembed::fetch(
            "https://www.youtube.com/oembed",
            format!("https://www.youtube.com/watch?v={id}"),
        )
        .await?;
        info.thumbnail
            .get_or_insert_with(|| format!("https://i.ytimg.com/vi/{id}/hqdefault.jpg"));
        info.url = Some(format!("https://www.youtube.com/watch?v={id}"));
        Ok(info)
    }

    fn preview(&self, id: &str, _info: &ExternalInfo) -> Preview {
        Preview::Embed {
            url: format!("https://www.youtube-nocookie.com/embed/{id}"),
            aspect: Some(16.0 / 9.0),
        }
    }
}

/// Videos on Vimeo, by their numeric ID. Recognizes `vimeo.com/…` and `player.vimeo.com/video/…`
/// links, and asks Vimeo's oEmbed endpoint for the title and thumbnail.
#[derive(Debug, Clone, Copy, Default)]
pub struct Vimeo;

impl Source for Vimeo {
    const NAME: &'static str = "vimeo";

    fn kind(&self, _id: &str) -> Kind {
        Kind::Video
    }

    fn parse(&self, url: &str) -> Option<String> {
        let url = Url::parse(url.trim()).ok()?;
        if !matches!(url.scheme(), "http" | "https") {
            return None;
        }
        let host = url.host_str()?.trim_start_matches("www.");
        let segments: Vec<&str> = url.path_segments()?.filter(|segment| !segment.is_empty()).collect();
        let id = match (host, segments.as_slice()) {
            ("vimeo.com", [.., id]) | ("player.vimeo.com", ["video", id, ..]) => *id,
            _ => return None,
        };
        self.is_valid_id(id).then(|| id.to_owned())
    }

    fn is_valid_id(&self, id: &str) -> bool {
        !id.is_empty() && id.len() <= 20 && id.chars().all(|c| c.is_ascii_digit())
    }

    async fn resolve(&self, id: &str) -> laravel::Result<ExternalInfo> {
        let mut info = oembed::fetch("https://vimeo.com/api/oembed.json", format!("https://vimeo.com/{id}")).await?;
        info.url = Some(format!("https://vimeo.com/{id}"));
        Ok(info)
    }

    fn preview(&self, id: &str, _info: &ExternalInfo) -> Preview {
        Preview::Embed {
            url: format!("https://player.vimeo.com/video/{id}"),
            aspect: Some(16.0 / 9.0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn youtube_links() {
        for url in [
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=10",
            "https://youtu.be/dQw4w9WgXcQ",
            "https://m.youtube.com/shorts/dQw4w9WgXcQ",
            "https://www.youtube-nocookie.com/embed/dQw4w9WgXcQ",
        ] {
            assert_eq!(YouTube.parse(url).as_deref(), Some("dQw4w9WgXcQ"), "{url}");
        }
        assert_eq!(YouTube.parse("https://example.com/watch?v=dQw4w9WgXcQ"), None);
        assert_eq!(YouTube.parse("https://youtu.be/short"), None);
        assert_eq!(YouTube.parse("javascript://youtu.be/dQw4w9WgXcQ"), None);
    }

    #[test]
    fn vimeo_links() {
        assert_eq!(Vimeo.parse("https://vimeo.com/76979871").as_deref(), Some("76979871"));
        assert_eq!(
            Vimeo.parse("https://player.vimeo.com/video/76979871").as_deref(),
            Some("76979871")
        );
        assert_eq!(Vimeo.parse("https://vimeo.com/channels/staff").as_deref(), None);
    }

    #[test]
    fn the_other_youtube_paths_and_invalid_ids() {
        for url in [
            "https://www.youtube.com/live/dQw4w9WgXcQ",
            "https://www.youtube.com/v/dQw4w9WgXcQ",
            "https://www.youtube.com/embed/dQw4w9WgXcQ",
            "https://music.youtube.com/watch?v=dQw4w9WgXcQ",
        ] {
            assert_eq!(YouTube.parse(url).as_deref(), Some("dQw4w9WgXcQ"), "{url}");
        }
        assert_eq!(YouTube.parse("https://www.youtube.com/channel/abc"), None);
        assert_eq!(YouTube.parse("https://www.youtube.com/watch?x=1"), None);
        assert_eq!(YouTube.parse("not a url"), None);
        assert!(YouTube.is_valid_id("dQw4w9WgXcQ"));
        assert!(!YouTube.is_valid_id("dQw4w9WgXc!"));
        assert!(!YouTube.is_valid_id("short"));
        assert!(Vimeo.is_valid_id("76979871"));
        assert!(!Vimeo.is_valid_id(""));
        assert!(!Vimeo.is_valid_id("76979871a"));
        assert!(!Vimeo.is_valid_id("123456789012345678901"));
    }

    #[test]
    fn a_video_resolves_through_oembed() {
        crate::test_support::in_app(async || {
            let _http = laravel::http::client::fake()
                .with("youtube.com/oembed*", serde_json::json!({ "title": "A video" }))
                .with(
                    "vimeo.com/api/oembed.json*",
                    serde_json::json!({ "title": "A film", "thumbnail_url": "https://i.vimeocdn.example/t.jpg" }),
                );
            let info = YouTube.resolve("dQw4w9WgXcQ").await.unwrap();
            assert_eq!(info.title.as_deref(), Some("A video"));
            assert_eq!(
                info.thumbnail.as_deref(),
                Some("https://i.ytimg.com/vi/dQw4w9WgXcQ/hqdefault.jpg")
            );
            assert_eq!(info.url.as_deref(), Some("https://www.youtube.com/watch?v=dQw4w9WgXcQ"));
            let info = Vimeo.resolve("76979871").await.unwrap();
            assert_eq!(info.title.as_deref(), Some("A film"));
            assert_eq!(info.thumbnail.as_deref(), Some("https://i.vimeocdn.example/t.jpg"));
            assert_eq!(info.url.as_deref(), Some("https://vimeo.com/76979871"));
        });
    }
}
