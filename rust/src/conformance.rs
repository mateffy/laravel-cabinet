//! The conformance tables of the shared specification (`spec/conformance/*.json`): inputs and the
//! outputs of the Rust reference, for the PHP package to check against.
//!
//! Each test builds its table from the functions here and compares it with the file. Set
//! `CABINET_WRITE_CONFORMANCE=1` to write the files instead, after a deliberate change.

use std::path::PathBuf;
use std::sync::Arc;

use serde_json::{Value, json};

use crate::file::{
    clean_file_name, extension_of_mime, known_mime_types, mime_of, mime_of_name, sniff, storage_extension,
};
use crate::path::check_folder_name;
use crate::registry::Registry;
use crate::sources::{ExternalInfo, Link, Scheme, Source, Vimeo, YouTube};
use crate::transform::{Cloudflare, Imgproxy, Original, Transformer, target_size};
use crate::{Fit, FolderPath, Format, Kind, Rules, Spec};

fn check(file: &str, table: &Value) {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../spec/conformance")
        .join(file);
    let text = serde_json::to_string_pretty(table).unwrap() + "\n";
    if std::env::var_os("CABINET_WRITE_CONFORMANCE").is_some() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
        return;
    }
    let stored = std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let stored: Value = serde_json::from_str(&stored).unwrap();
    assert_eq!(
        stored, *table,
        "{file} differs from the Rust reference; run with CABINET_WRITE_CONFORMANCE=1 after a deliberate change"
    );
}

const MIME_TYPES: [&str; 22] = [
    "image/png",
    "image/svg+xml",
    "IMAGE/JPEG",
    "video/mp4; codecs=avc1",
    "audio/mpeg",
    "application/pdf",
    "application/zip",
    "application/x-7z-compressed",
    "application/gzip",
    "text/csv",
    "application/vnd.ms-excel",
    "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
    "application/vnd.oasis.opendocument.spreadsheet",
    "application/vnd.openxmlformats-officedocument.presentationml.presentation",
    "application/vnd.ms-powerpoint",
    "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
    "application/msword",
    "application/rtf",
    "text/plain",
    "application/json",
    "text/markdown",
    "application/octet-stream",
];

const EXTENSIONS: [&str; 18] = [
    "png", "JPG", "heic", "mkv", "m4a", "pdf", "docx", "pages", "csv", "numbers", "key", "pptx", "7z", "tgz", "yml",
    "toml", "exe", "",
];

const HEADS: [&[u8]; 16] = [
    b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR",
    b"\xff\xd8\xff\xe0\0\x10JFIF",
    b"GIF87a\x01\0\x01\0",
    b"GIF89a\x01\0\x01\0",
    b"RIFF\x24\0\0\0WEBPVP8 ",
    b"\0\0\0\x1cftypavif\0\0",
    b"\0\0\0\x18ftypmp42\0\0",
    b"\0\0\0\x20ftypisom\0\0",
    b"%PDF-1.7\n",
    b"PK\x03\x04\x14\0\x06\0",
    b"\x1a\x45\xdf\xa3\x01\0\0\0",
    b"ID3\x04\0\0\0\0",
    b"OggS\0\x02\0\0",
    b"RIFF\x24\0\0\0WAVEfmt ",
    b"hello, world",
    b"",
];

const FILES: [(&[u8], &str); 8] = [
    (b"\x89PNG\r\n\x1a\n", "notes.txt"),
    (b"PK\x03\x04....", "offer.docx"),
    (b"PK\x03\x04....", "bundle.zip"),
    (b"PK\x03\x04....", "bundle"),
    (b"name,email\n", "contacts.csv"),
    (b"plain words", "letter"),
    (b"%PDF-1.4", "scan.jpg"),
    (b"RIFF\x24\0\0\0WAVEfmt ", "voice.wav"),
];

const IMGPROXY_KEY: &str = "943b421c9eb07c830af81030552c86009268de4e532ba2ee2eab8247c6da0881";
const IMGPROXY_SALT: &str = "520f986b998545b4785e0defbc4f3c1203f22de2374a3d53cb7a7fe9fea309c5";

#[test]
fn kinds() {
    let registry = Registry::default();
    let mime_kinds: Vec<Value> = MIME_TYPES
        .iter()
        .map(|mime| json!({ "mime": mime, "kind": Kind::of_mime(mime) }))
        .collect();
    let extension_kinds: Vec<Value> = EXTENSIONS
        .iter()
        .map(|extension| json!({ "extension": extension, "kind": Kind::of_extension(extension) }))
        .collect();
    let detect: Vec<Value> = [
        ("application/octet-stream", "data.csv"),
        ("application/octet-stream", "slides.KEY"),
        ("application/octet-stream", "archive"),
        ("text/plain", "notes.csv"),
        ("image/png", "photo.pdf"),
    ]
    .iter()
    .map(|(mime, name)| json!({ "mime": mime, "name": name, "kind": registry.kind_of(mime, name) }))
    .collect();
    let sniffed: Vec<Value> = HEADS
        .iter()
        .map(|head| json!({ "bytes": hex::encode(head), "mime": sniff(head) }))
        .collect();
    let names = [
        "photo.PNG",
        "scan.jpeg",
        "notes.log",
        "README",
        "archive.tar.gz",
        "offer.docx",
        "book.epub",
        "movie.mov",
        ".env",
        "data.",
    ];
    let name_mimes: Vec<Value> = names
        .iter()
        .map(|name| json!({ "name": name, "mime": mime_of_name(name) }))
        .collect();
    let mime_of_file: Vec<Value> = FILES
        .iter()
        .map(|(head, name)| json!({ "bytes": hex::encode(head), "name": name, "mime": mime_of(head, name) }))
        .collect();
    let mut mimes: Vec<&str> = known_mime_types().map(|(_, mime)| mime).collect();
    mimes.dedup();
    mimes.push("application/x-unknown");
    let mime_extensions: Vec<Value> = mimes
        .iter()
        .map(|mime| json!({ "mime": mime, "extension": extension_of_mime(mime) }))
        .collect();
    let storage: Vec<Value> = [
        ("offer.pdf", "application/pdf"),
        ("Contacts.CSV", "text/csv"),
        ("photo", "image/jpeg"),
        ("README", "text/markdown"),
        ("blob", "application/x-unknown"),
        ("backup.verylongextension", "application/zip"),
        ("name.tar.gz", "application/gzip"),
        ("weird.p_g", "image/png"),
        ("über.jpé", "image/jpeg"),
    ]
    .iter()
    .map(|(name, mime)| json!({ "name": name, "mime": mime, "original": format!("original.{}", storage_extension(name, mime)) }))
    .collect();
    check(
        "kinds.json",
        &json!({
            "description": "Kinds and MIME types (specification sections 5 and 6). `mime_kinds`: Kind::of_mime. `extension_kinds`: Kind::of_extension. `detect`: the kind of a file from its MIME type, and from its name when the MIME type gives `other`. `sniff`: the MIME type of the first bytes (hex), or null. `name_mimes`: the MIME type of a name's extension, or null. `mime_of`: the MIME type of a file: from its first bytes; from its name when the bytes give nothing, or give application/zip and the name gives a type; else application/octet-stream. `mime_extensions`: the extension of a MIME type, or null. `storage`: the file name of a stored original.",
            "mime_kinds": mime_kinds,
            "extension_kinds": extension_kinds,
            "detect": detect,
            "sniff": sniffed,
            "name_mimes": name_mimes,
            "mime_of": mime_of_file,
            "mime_extensions": mime_extensions,
            "storage": storage,
        }),
    );
}

fn path_case(input: &str) -> Value {
    match FolderPath::parse(input) {
        Ok(path) => {
            json!({ "path": input, "valid": true, "normalized": path.as_str(), "reserved": path.is_reserved() })
        }
        Err(error) => json!({ "path": input, "valid": false, "error": error.to_string() }),
    }
}

#[test]
fn paths() {
    let inputs = [
        "",
        "/",
        "contacts/42",
        "/contacts/42/",
        "Contacts/Ünïcode ✓",
        "a//b",
        "a/./b",
        "a/../b",
        "..",
        "a/\u{0}b",
        "a/b\u{7}",
        "a\\b",
        " a",
        "a/b ",
        "connections/teams/@recent",
        "a@b/c",
    ];
    let mut paths: Vec<Value> = inputs.iter().map(|input| path_case(input)).collect();
    paths.push(path_case(&"x".repeat(256)));
    paths.push(path_case(&vec!["y".repeat(100); 6].join("/")));
    let folder_names: Vec<Value> = [
        "Site visit",
        "  Q1 2026 ",
        "a/b",
        "..",
        "@recent",
        "mail@home",
        "tab\there",
        "",
    ]
    .iter()
    .map(|name| match check_folder_name(name) {
        Ok(stored) => json!({ "name": name, "valid": true, "stored": stored }),
        Err(error) => json!({ "name": name, "valid": false, "error": error.to_string() }),
    })
    .collect();
    let base = FolderPath::parse("contacts").unwrap();
    let children: Vec<Value> = ["42", "a/b", "..", ".", "", "  spaced  ", "tab\tkey", "ok-key"]
        .iter()
        .map(|key| json!({ "base": "contacts", "key": key, "path": base.child(key).as_str() }))
        .collect();
    let long_name = format!("{}.txt", "é".repeat(200));
    let clean: Vec<Value> = [
        "../../etc/passwd",
        "C:\\Users\\me\\report.pdf",
        ".env",
        "  \u{0} ",
        "...hidden.txt",
        "  spaced name.pdf  ",
        "tab\tname.txt",
        long_name.as_str(),
    ]
    .iter()
    .map(|name| json!({ "name": name, "clean": clean_file_name(name) }))
    .collect();
    check(
        "paths.json",
        &json!({
            "description": "Folder paths (specification sections 2 and 6). `paths`: FolderPath::parse, with the normalized path or the error message, and whether the path is reserved for feeds (a segment starts with `@`; such paths can be listed but take no new folders or entries). `folder_names`: the name of a new user folder, trimmed, or the error. `children`: the path of a model's folder, where any key becomes one segment. `clean_file_names`: the name that an upload keeps.",
            "paths": paths,
            "folder_names": folder_names,
            "children": children,
            "clean_file_names": clean,
        }),
    );
}

#[test]
fn rules() {
    let media = Rules::new().accepts([Kind::Image, Kind::Video]).max_megabytes(10);
    let checks: Vec<Value> = [
        (media.clone(), Kind::Image, "disk", Some(1024)),
        (media.clone(), Kind::Pdf, "disk", Some(1024)),
        (media.clone(), Kind::Image, "disk", Some(10 * 1024 * 1024 + 1)),
        (media, Kind::Image, "disk", Some(10 * 1024 * 1024)),
        (
            Rules::new().source_name("youtube").source_name("vimeo"),
            Kind::Video,
            "disk",
            Some(5),
        ),
        (
            Rules::new().accepts([Kind::Pdf]).source_name("disk").max_megabytes(1),
            Kind::Image,
            "youtube",
            Some(50 * 1024 * 1024),
        ),
        (
            Rules::new().source_name("disk").max_megabytes(1),
            Kind::Image,
            "youtube",
            Some(50 * 1024 * 1024),
        ),
        (Rules::new().max_megabytes(1), Kind::Video, "youtube", None),
        (
            Rules {
                max_bytes: Some(262_144),
                ..Rules::default()
            },
            Kind::Text,
            "disk",
            Some(1_572_864),
        ),
        (Rules::new(), Kind::Other, "anything", Some(u64::MAX / 2)),
    ]
    .into_iter()
    .map(|(rules, kind, source, size)| {
        let error = rules.allows(kind, source, size).err();
        json!({ "rules": rules, "kind": kind, "source": source, "size": size, "error": error })
    })
    .collect();
    let with_variants = |name: &str| Rules {
        variants: vec![name.to_owned()],
        ..Rules::default()
    };
    let narrowing: Vec<Value> = [
        (
            Rules::new().accepts([Kind::Image, Kind::Video]).max_megabytes(10),
            Rules::new().accepts([Kind::Video, Kind::Pdf]).max_megabytes(20),
        ),
        (Rules::new().accepts([Kind::Image]), Rules::new().accepts([Kind::Pdf])),
        (Rules::new(), Rules::new().accepts([Kind::Pdf]).source_name("disk")),
        (
            Rules::new().source_name("disk").source_name("youtube"),
            Rules::new().source_name("youtube"),
        ),
        (Rules::new().max_megabytes(5), Rules::new().single()),
        (with_variants("thumb"), with_variants("card")),
    ]
    .into_iter()
    .map(|(outer, inner)| json!({ "outer": outer, "inner": inner, "result": outer.narrow(&inner) }))
    .collect();
    let megabytes: Vec<Value> = [
        0, 1, 52_428, 52_429, 104_857, 262_144, 1_048_576, 1_572_864, 10_433_331, 10_433_332,
    ]
    .into_iter()
    .map(|bytes| json!({ "bytes": bytes, "megabytes": crate::folders::megabytes(bytes) }))
    .collect();
    check(
        "rules.json",
        &json!({
            "description": "Folder rules (specification section 3). `checks`: the first failing check (kind, then source, then size) gives `error`, or null; roles use the same messages. `narrowing`: the rules of a user folder (`inner`) inside a folder with the rules `outer`. When `accepts` or `sources` of both are not empty and have no item in common, the result keeps `outer`'s list, because an empty list would mean all. `megabytes`: the numbers of the size message, bytes / 1048576 with one decimal place, rounded half up: (bytes * 10 + 524288) div 1048576 tenths.",
            "checks": checks,
            "narrowing": narrowing,
            "megabytes": megabytes,
        }),
    );
}

fn spec_name(spec: &Spec) -> String {
    match (spec.width, spec.height, spec.fit) {
        (None, None, _) => "original".to_owned(),
        (Some(width), None, _) => format!("width({width})"),
        (None, Some(height), _) => format!("height({height})"),
        (Some(width), Some(height), fit) => {
            let fit = match fit {
                Fit::Cover => "cover",
                Fit::Contain => "contain",
                Fit::Fill => "fill",
            };
            format!("{fit}({width}, {height})")
        }
    }
}

#[test]
fn variants() {
    let specs = [
        Spec::original(),
        Spec::cover(320, 320),
        Spec::cover(1200, 400),
        Spec::contain(300, 300),
        Spec::contain(3000, 3000),
        Spec::fill(300, 100),
        Spec::width(200),
        Spec::width(4000),
        Spec::height(100),
        Spec::cover(333, 333),
    ];
    let originals = [(1000, 500), (500, 1000), (1001, 667), (100, 50), (1, 1)];
    let mut sizes = Vec::new();
    for spec in &specs {
        for (width, height) in originals {
            let (scaled, cropped) = target_size(width, height, spec);
            let crop = (spec.fit == Fit::Cover && scaled != cropped).then(|| {
                json!({
                    "x": (scaled.0 - cropped.0) / 2,
                    "y": (scaled.1 - cropped.1) / 2,
                    "width": cropped.0,
                    "height": cropped.1,
                })
            });
            sizes.push(json!({
                "spec": spec_name(spec),
                "original": [width, height],
                "resize": [scaled.0, scaled.1],
                "crop": crop,
                "output": [cropped.0, cropped.1],
            }));
        }
    }
    let formats: Vec<Value> = [
        (None, Some(Format::Jpeg)),
        (None, Some(Format::Png)),
        (None, None),
        (Some(Format::Webp), Some(Format::Jpeg)),
        (Some(Format::Avif), Some(Format::Png)),
    ]
    .into_iter()
    .map(|(format, original)| {
        let output = Spec {
            format,
            ..Spec::width(10)
        }
        .output_format(original);
        let native = if output == Format::Avif { Format::Webp } else { output };
        json!({
            "format": format,
            "original": original,
            "output": output,
            "native": native,
            "extension": native.extension(),
            "mime": native.mime(),
        })
    })
    .collect();
    let original = Original {
        url: "https://app.example.com/storage/cabinet/01jf8q/original.jpg",
        format: Some(Format::Jpeg),
    };
    let imgproxy = Imgproxy::new("https://img.example.com");
    let signed = Imgproxy::new("https://img.example.com")
        .signed(IMGPROXY_KEY, IMGPROXY_SALT)
        .unwrap();
    let cloudflare = Cloudflare::new("https://example.com");
    let urls: Vec<Value> = [
        Spec::cover(320, 320).format(Format::Webp),
        Spec::contain(1200, 1200).format(Format::Jpeg).quality(70),
        Spec::fill(300, 100),
        Spec::width(1920),
    ]
    .iter()
    .map(|spec| {
        json!({
            "spec": spec_name(spec),
            "format": spec.format,
            "quality": spec.quality,
            "original": original.url,
            "imgproxy": imgproxy.url(original, spec),
            "imgproxy_signed": signed.url(original, spec),
            "cloudflare": cloudflare.url(original, spec),
        })
    })
    .collect();
    check(
        "variants.json",
        &json!({
            "description": "Variants (specification section 7). `sizes`: the size an image is resized to, the crop box after that (cover only, centered, integer division), and the output size. `formats`: the output format of a variant from its own format and the original's (null: not a variant format, such as GIF); the native transformer writes WebP for AVIF. Quality is 82 when a variant gives none. `urls`: imgproxy URLs at `imgproxy_base` (unsigned, and signed with `imgproxy_key` and `imgproxy_salt`), and Cloudflare URLs for the zone `https://example.com`.",
            "sizes": sizes,
            "formats": formats,
            "imgproxy_base": "https://img.example.com",
            "imgproxy_key": IMGPROXY_KEY,
            "imgproxy_salt": IMGPROXY_SALT,
            "urls": urls,
        }),
    );
}

#[test]
fn sources() {
    let spotify = Link::new().scheme(Scheme::new("spotify").kind(Kind::Audio).embed(|uri| {
        let id = uri.rsplit([':', '/']).next()?;
        Some(format!("https://open.spotify.com/embed/track/{id}"))
    }));
    let registry = Registry {
        sources: vec![
            Arc::new(spotify.clone()),
            Arc::new(crate::sources::Disk),
            Arc::new(YouTube),
            Arc::new(Vimeo),
        ],
        ..Registry::default()
    };
    let urls = [
        "https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=10",
        "https://youtu.be/dQw4w9WgXcQ",
        "https://m.youtube.com/shorts/dQw4w9WgXcQ",
        "https://www.youtube-nocookie.com/embed/dQw4w9WgXcQ",
        "https://www.youtube.com/live/dQw4w9WgXcQ",
        "https://music.youtube.com/watch?v=dQw4w9WgXcQ",
        "https://youtu.be/short",
        "https://example.com/watch?v=dQw4w9WgXcQ",
        "javascript://youtu.be/dQw4w9WgXcQ",
        "https://vimeo.com/76979871",
        "https://player.vimeo.com/video/76979871",
        "https://vimeo.com/channels/staff",
        " https://example.com/a ",
        "http://example.com",
        "https://exa mple.com",
        "ftp://example.com/file",
        "spotify:track:4uLU6hMCjMI75M1A2tKUQC",
        "spotify://track/4uLU6hMCjMI75M1A2tKUQC",
        "spotify:",
        "javascript:alert(1)",
        "figma://file/1",
        "mailto:someone@example.com",
    ];
    let cases: Vec<Value> = urls
        .iter()
        .map(|url| match registry.source_for_url(url) {
            Ok((source, id)) => json!({ "url": url, "source": source.name(), "id": id, "kind": source.kind(&id) }),
            Err(error) => json!({ "url": url, "source": null, "error": error.to_string() }),
        })
        .collect();
    let ids: Vec<Value> = [
        ("youtube", "dQw4w9WgXcQ"),
        ("youtube", "nope"),
        ("youtube", "dQw4w9WgXc!"),
        ("vimeo", "76979871"),
        ("vimeo", "7697987a"),
        ("disk", "anything"),
        ("link", "https://example.com"),
        ("link", "spotify:track:1"),
        ("link", "javascript:alert(1)"),
    ]
    .iter()
    .map(|(source, id)| {
        let valid = registry.source(source).unwrap().is_valid_id(id);
        json!({ "source": source, "id": id, "valid": valid })
    })
    .collect();
    let info = ExternalInfo::default();
    let previews: Vec<Value> = [
        ("youtube", "dQw4w9WgXcQ"),
        ("vimeo", "76979871"),
        ("link", "https://example.com/docs"),
        ("link", "spotify:track:4uLU6hMCjMI75M1A2tKUQC"),
    ]
    .iter()
    .map(|(source, id)| json!({ "source": source, "id": id, "preview": registry.source(source).unwrap().preview(id, &info) }))
    .collect();
    let titles: Vec<Value> = [
        "https://www.example.com/docs/",
        "https://example.com",
        "spotify:track:abc",
        "spotify://track/abc",
    ]
    .iter()
    .map(|uri| {
        let info = futures::executor::block_on(Source::resolve(&spotify, uri)).unwrap();
        json!({ "uri": uri, "title": info.title, "url": info.url })
    })
    .collect();
    check(
        "sources.json",
        &json!({
            "description": "Sources (specification section 8). The registered sources are disk, youtube, vimeo, and link with the scheme `spotify` (kind audio, and an embed of the last part of the URI). A URL goes to the first source that recognizes it, with link last; `source: null` is a refusal, with its message. `ids`: IDs given directly. `previews`: how the browser shows an item. `link_titles`: the name and URL of a link that nobody named; links never fetch the URI.",
            "link_schemes": [{ "name": "spotify", "kind": "audio", "embed": "https://open.spotify.com/embed/track/{last part of the URI}" }],
            "cases": cases,
            "ids": ids,
            "previews": previews,
            "link_titles": titles,
        }),
    );
}
