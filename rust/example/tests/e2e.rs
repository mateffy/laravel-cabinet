//! The end-to-end test of the example: starts the real binary and drives its HTTP API over TCP.
//!
//! Run it from the example's own workspace: `cd rust/example && cargo test --test e2e`.
//!
//! The test runs the binary as a child process on a free port, with a temporary SQLite database
//! and storage directory. It removes them again when it finishes, also when an assertion fails.

use std::fs;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use reqwest::StatusCode;
use reqwest::blocking::{Client, multipart};
use serde_json::{Value, json};

/// A real 1×1 PNG.
const PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00,
    0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90, 0x77, 0x53, 0xde, 0x00, 0x00, 0x00, 0x0c, 0x49,
    0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0xf8, 0xcf, 0xc0, 0x00, 0x00, 0x03, 0x01, 0x01, 0x00, 0xc9, 0xfe, 0x92, 0xef,
    0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
];

/// A minimal PDF.
const PDF: &[u8] = b"%PDF-1.4\n1 0 obj << >> endobj\ntrailer << >>\n%%EOF\n";

#[test]
fn the_example_serves_its_api_over_http() {
    let Some(binary) = option_env!("CARGO_BIN_EXE_cabinet-demo").map(PathBuf::from) else {
        eprintln!("skipping the end-to-end test: cargo did not build the example's binary");
        return;
    };
    let mut example = Example::start(binary);
    // reqwest is built without a TLS provider; the client needs one installed even for plain HTTP.
    #[allow(
        deprecated,
        reason = "the workspace's HTTP stack builds rustls with ring, not aws-lc-rs"
    )]
    let _ = rustls::crypto::ring::default_provider().install_default();
    // The web group's CSRF middleware trusts `Sec-Fetch-Site: same-origin`, as a browser sends.
    let mut headers = reqwest::header::HeaderMap::new();
    headers.insert(
        "sec-fetch-site",
        reqwest::header::HeaderValue::from_static("same-origin"),
    );
    let client = Client::builder()
        .default_headers(headers)
        .timeout(Duration::from_secs(30))
        .build()
        .expect("the HTTP client");

    // The database schema and the demo's contacts, on the real command line.
    let output = example.run(&["--no-interaction", "migrate"]);
    assert!(
        output.status.success(),
        "`migrate` failed:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let output = example.run(&["--no-interaction", "db:seed"]);
    assert!(
        output.status.success(),
        "`db:seed` failed:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );

    // An authorizer that refuses answers 403, also over HTTP.
    let deny_port = free_port();
    example.spawn(deny_port, true);
    let deny = example.wait_up(&client, deny_port);
    let refused = client
        .get(format!("{deny}/cabinet/folders?path=contacts/1/photos"))
        .send()
        .expect("the request");
    assert_eq!(
        refused.status(),
        StatusCode::FORBIDDEN,
        "the denied request answered {}",
        refused.status()
    );
    let _ = refused.text();
    example.stop_last();

    let port = free_port();
    example.spawn(port, false);
    let base = example.wait_up(&client, port);
    let disk = example.storage();

    flow(&client, &base, &disk);
}

/// One complete flow: folders, uploads, files, a variant, changes, references, and the errors.
fn flow(client: &Client, base: &str, disk: &Path) {
    // The fixed folder of contact 1: the JSON shape.
    let listing = get(client, &format!("{base}/cabinet/folders?path=contacts/1/photos"));
    assert_eq!(listing["folder"]["path"], "contacts/1/photos");
    assert_eq!(listing["folder"]["kind"], "fixed");
    assert_eq!(listing["folder"]["editable"], false);
    assert_eq!(listing["folder"]["label"], "Photos");
    assert!(!listing["breadcrumbs"].as_array().unwrap().is_empty());
    let seeded = &listing["entries"][0];
    assert_eq!(seeded["kind"], "image");
    assert!(seeded["id"].is_string(), "{seeded}");
    assert!(seeded["size"].is_u64(), "{seeded}");
    assert!(seeded["mime"].is_string(), "{seeded}");
    assert!(seeded["url"].as_str().unwrap().ends_with("/content"), "{seeded}");

    // A user folder.
    let folder = post(
        client,
        &format!("{base}/cabinet/folders"),
        json!({
            "parent": "contacts/1/photos",
            "name": "Summer",
        }),
        StatusCode::CREATED,
    );
    assert_eq!(folder["path"], "contacts/1/photos/Summer");
    assert_eq!(folder["kind"], "dynamic");
    assert_eq!(folder["editable"], true);

    // A real PNG and a real PDF, as multipart bodies.
    let photo = upload(client, base, "contacts/1/photos/Summer", "photo.png", "image/png", PNG);
    let photo_id = text(&photo["entry"], "id");
    let entry = &photo["entry"];
    assert_eq!(entry["name"], "photo.png");
    assert_eq!(entry["kind"], "image");
    assert_eq!(entry["mime"], "image/png");
    assert_eq!(entry["size"], PNG.len() as u64);
    assert_eq!(entry["source"], "disk");
    assert_eq!(entry["url"], format!("/cabinet/entries/{photo_id}/content"));
    assert_eq!(entry["download_url"], format!("/cabinet/entries/{photo_id}/download"));
    assert_eq!(
        entry["variants"]["thumb"],
        format!("/cabinet/entries/{photo_id}/variants/thumb")
    );
    assert_eq!(photo["replaced"], json!([]));

    let pdf = upload(
        client,
        base,
        "contacts/1/documents",
        "brief.pdf",
        "application/pdf",
        PDF,
    );
    let pdf_id = text(&pdf["entry"], "id");
    assert_eq!(pdf["entry"]["kind"], "pdf");
    assert_eq!(pdf["entry"]["mime"], "application/pdf");
    assert_eq!(pdf["entry"]["size"], PDF.len() as u64);

    // The listing and the entry JSON, read back.
    let listing = get(client, &format!("{base}/cabinet/folders?path=contacts/1/photos/Summer"));
    let names: Vec<&str> = listing["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["photo.png"]);
    let shown = get(client, &format!("{base}/cabinet/entries/{photo_id}"));
    assert_eq!(shown["entry"]["id"], photo_id);
    assert_eq!(shown["entry"]["size"], PNG.len() as u64);
    assert!(shown["references"].as_array().unwrap().is_empty());

    // The bytes come back, inline and as a download.
    let content = client
        .get(format!("{base}/cabinet/entries/{photo_id}/content"))
        .send()
        .expect("the content request");
    assert_eq!(content.status(), StatusCode::OK);
    assert_eq!(content.headers()["content-type"], "image/png");
    assert_eq!(content.headers()["x-content-type-options"], "nosniff");
    assert_eq!(content.bytes().unwrap().as_ref(), PNG);

    let download = client
        .get(format!("{base}/cabinet/entries/{photo_id}/download"))
        .send()
        .expect("the download request");
    assert_eq!(download.status(), StatusCode::OK);
    assert!(
        download.headers()["content-disposition"]
            .to_str()
            .unwrap()
            .contains("photo.png"),
        "{:?}",
        download.headers()
    );
    assert_eq!(download.bytes().unwrap().as_ref(), PNG);

    // A byte range: 206, the right slice, and the range in the answer.
    let range = client
        .get(format!("{base}/cabinet/entries/{photo_id}/content"))
        .header("range", "bytes=0-9")
        .send()
        .expect("the range request");
    assert_eq!(range.status(), StatusCode::PARTIAL_CONTENT);
    assert_eq!(range.headers()["content-range"], format!("bytes 0-9/{}", PNG.len()));
    assert_eq!(range.bytes().unwrap().as_ref(), &PNG[..10]);

    // A variant: an image, and its bytes on the disk, not only in the database.
    let variant = client
        .get(format!("{base}/cabinet/entries/{photo_id}/variants/thumb"))
        .send()
        .expect("the variant request");
    assert_eq!(variant.status(), StatusCode::OK);
    assert_eq!(variant.headers()["content-type"], "image/webp");
    let webp = variant.bytes().unwrap();
    assert_eq!(&webp[..4], b"RIFF", "the variant is not a WebP");
    assert_eq!(&webp[8..12], b"WEBP", "the variant is not a WebP");
    let directory = disk.join("cabinet").join(&photo_id);
    assert!(
        directory.join("original.png").is_file(),
        "{} is missing",
        directory.display()
    );
    assert!(
        directory.join("thumb.webp").is_file(),
        "{} is missing",
        directory.display()
    );

    // Rename, move, reorder, duplicate, and delete.
    let renamed = patch(
        client,
        &format!("{base}/cabinet/entries/{photo_id}"),
        json!({"name": "Renamed.png"}),
    );
    assert_eq!(renamed["name"], "Renamed.png");
    let moved = patch(
        client,
        &format!("{base}/cabinet/entries/{photo_id}"),
        json!({"folder": "contacts/1/photos"}),
    );
    assert_eq!(moved["folder"], "contacts/1/photos");
    let summer = get(client, &format!("{base}/cabinet/folders?path=contacts/1/photos/Summer"));
    assert!(summer["entries"].as_array().unwrap().is_empty(), "{summer}");

    let later = upload(client, base, "contacts/1/photos", "later.png", "image/png", PNG);
    let later_id = text(&later["entry"], "id");
    let repositioned = patch(
        client,
        &format!("{base}/cabinet/entries/{later_id}"),
        json!({"position": 0}),
    );
    assert_eq!(repositioned["position"], 0);
    let photos = get(client, &format!("{base}/cabinet/folders?path=contacts/1/photos"));
    assert_eq!(photos["entries"][0]["id"], later_id.as_str(), "{photos}");

    let duplicate = post(
        client,
        &format!("{base}/cabinet/entries/{photo_id}/duplicates"),
        json!({"folder": "contacts/1/photos"}),
        StatusCode::CREATED,
    );
    let duplicate_id = text(&duplicate, "id");
    assert_ne!(duplicate_id, photo_id);
    assert_eq!(duplicate["name"], "Renamed.png");
    assert!(
        disk.join("cabinet").join(&duplicate_id).join("original.png").is_file(),
        "the duplicate's bytes are not on the disk"
    );

    let deleted = client
        .delete(format!("{base}/cabinet/entries/{duplicate_id}"))
        .send()
        .expect("the delete request");
    assert_eq!(deleted.status(), StatusCode::NO_CONTENT);
    assert!(
        !disk.join("cabinet").join(&duplicate_id).exists(),
        "the duplicate's file is still there"
    );
    assert!(
        disk.join("cabinet").join(&photo_id).exists(),
        "the original's file went too"
    );

    // A reference: role `logo` shows in the entry's details; role `contract` restricts deletion.
    let attached = client
        .post(format!("{base}/_e2e/references"))
        .json(&json!({"contact": 1, "role": "logo", "entry": photo_id}))
        .send()
        .expect("the attach request");
    assert_eq!(attached.status(), StatusCode::NO_CONTENT);
    let shown = get(client, &format!("{base}/cabinet/entries/{photo_id}"));
    let reference = &shown["references"][0];
    assert_eq!(reference["role"], "logo");
    assert_eq!(reference["model_type"], "contact");
    assert_eq!(reference["model_key"], "1");
    assert_eq!(reference["title"], "Acme Corp");

    let attached = client
        .post(format!("{base}/_e2e/references"))
        .json(&json!({"contact": 1, "role": "contract", "entry": pdf_id}))
        .send()
        .expect("the attach request");
    assert_eq!(attached.status(), StatusCode::NO_CONTENT);
    let refused = client
        .delete(format!("{base}/cabinet/entries/{pdf_id}"))
        .send()
        .expect("the delete request");
    assert_eq!(
        refused.status(),
        StatusCode::CONFLICT,
        "the restricted delete answered {}",
        refused.status()
    );
    assert!(
        disk.join("cabinet").join(&pdf_id).exists(),
        "the restricted delete removed the file"
    );

    // The error paths: an unknown entry, and an upload the folder refuses.
    let missing = client
        .get(format!("{base}/cabinet/entries/does-not-exist"))
        .send()
        .expect("the missing request");
    assert_eq!(missing.status(), StatusCode::NOT_FOUND);

    let refused = upload_response(
        client,
        base,
        "contacts/1/photos",
        "notes.txt",
        "text/plain",
        b"not an image",
    );
    assert_eq!(
        refused.status(),
        StatusCode::UNPROCESSABLE_ENTITY,
        "the refused upload answered {}",
        refused.status()
    );
}

/// The running example: its temporary directory, its log, and its child processes.
struct Example {
    binary: PathBuf,
    base: PathBuf,
    log: PathBuf,
    children: Vec<Child>,
}

impl Example {
    fn start(binary: PathBuf) -> Self {
        let unique = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let base = std::env::temp_dir().join(format!("cabinet-e2e-{}-{unique}", std::process::id()));
        fs::create_dir_all(&base).expect("the temporary directory");
        // The error pages render the app's view, which reads the Vite manifest.
        let app = Path::new(env!("CARGO_MANIFEST_DIR"));
        copy_dir(&app.join("resources"), &base.join("resources"));
        copy_dir(&app.join("public"), &base.join("public"));
        let log = base.join("server.log");
        Self {
            binary,
            base,
            log,
            children: Vec::new(),
        }
    }

    /// The disk's root: `APP_BASE_PATH/storage/app/private`.
    fn storage(&self) -> PathBuf {
        self.base.join("storage/app/private")
    }

    /// Runs a console command, with the server's environment.
    fn run(&self, args: &[&str]) -> Output {
        Command::new(&self.binary)
            .args(args)
            .current_dir(&self.base)
            .envs(self.envs(0, false))
            .output()
            .expect("the example's console")
    }

    /// Starts `serve` on `port` as a child process, with its output in the log.
    fn spawn(&mut self, port: u16, deny: bool) {
        let output = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.log)
            .expect("the log file");
        let child = Command::new(&self.binary)
            .args(["serve", "--host", "127.0.0.1", "--port", &port.to_string()])
            .current_dir(&self.base)
            .envs(self.envs(port, deny))
            .stdout(Stdio::from(output.try_clone().expect("the log file")))
            .stderr(Stdio::from(output))
            .spawn()
            .expect("the example's server");
        self.children.push(child);
    }

    /// Waits for the last child to answer `/up`, up to 60 seconds.
    fn wait_up(&mut self, client: &Client, port: u16) -> String {
        let base = format!("http://127.0.0.1:{port}");
        let deadline = Instant::now() + Duration::from_secs(60);
        loop {
            if let Some(status) = self.children.last_mut().unwrap().try_wait().expect("try_wait") {
                panic!("the server exited early with {status}:\n{}", self.report());
            }
            if let Ok(response) = client.get(format!("{base}/up")).send()
                && response.status().is_success()
            {
                return base;
            }
            if Instant::now() > deadline {
                panic!("the server did not answer `/up` within 60 seconds:\n{}", self.report());
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    /// Kills the last child, such as the denying server.
    fn stop_last(&mut self) {
        if let Some(mut child) = self.children.pop() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    /// The child process's output, for a failure message.
    fn report(&self) -> String {
        fs::read_to_string(&self.log).unwrap_or_else(|_| "(the server wrote nothing)".to_owned())
    }

    fn envs(&self, port: u16, deny: bool) -> Vec<(String, String)> {
        let base = self.base.to_string_lossy().into_owned();
        let mut envs = vec![
            ("APP_NAME".to_owned(), "Acme CRM".to_owned()),
            ("APP_ENV".to_owned(), "local".to_owned()),
            ("APP_DEBUG".to_owned(), "true".to_owned()),
            (
                "APP_KEY".to_owned(),
                "base64:ppEhRBoixzw6H2vQ4qVDrh2yAjr5RbJxf0Z4Z2Ashxk=".to_owned(),
            ),
            ("APP_URL".to_owned(), format!("http://127.0.0.1:{port}")),
            ("APP_BASE_PATH".to_owned(), base.clone()),
            ("BCRYPT_ROUNDS".to_owned(), "4".to_owned()),
            ("BROADCAST_CONNECTION".to_owned(), "discard".to_owned()),
            ("CACHE_STORE".to_owned(), "memory".to_owned()),
            ("DB_CONNECTION".to_owned(), "sqlite".to_owned()),
            (
                "DATABASE_URL".to_owned(),
                format!("sqlite://{base}/database.sqlite?mode=rwc"),
            ),
            ("FEATURE_STORE".to_owned(), "memory".to_owned()),
            ("FILESYSTEM_DISK".to_owned(), "local".to_owned()),
            ("INERTIA_SSR".to_owned(), "false".to_owned()),
            ("LOG_CHANNEL".to_owned(), "stderr".to_owned()),
            ("LOG_LEVEL".to_owned(), "warn".to_owned()),
            ("MAIL_MAILER".to_owned(), "log".to_owned()),
            ("OTEL_SDK_DISABLED".to_owned(), "true".to_owned()),
            ("QUEUE_CONNECTION".to_owned(), "sync".to_owned()),
            ("SESSION_DRIVER".to_owned(), "memory".to_owned()),
            ("SMS_SENDER".to_owned(), "log".to_owned()),
            ("WORKFLOW_STORE".to_owned(), "memory".to_owned()),
            ("CABINET_E2E".to_owned(), "1".to_owned()),
        ];
        if deny {
            envs.push(("CABINET_DENY".to_owned(), "1".to_owned()));
        }
        envs
    }
}

impl Drop for Example {
    fn drop(&mut self) {
        for child in &mut self.children {
            let _ = child.kill();
            let _ = child.wait();
        }
        let _ = fs::remove_dir_all(&self.base);
    }
}

/// A free local port.
fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .expect("a free port")
        .local_addr()
        .expect("the port")
        .port()
}

fn get(client: &Client, url: &str) -> Value {
    let response = client.get(url).send().expect("the request");
    assert_eq!(
        response.status(),
        StatusCode::OK,
        "GET {url} answered {}",
        response.status()
    );
    response.json().expect("the JSON body")
}

fn post(client: &Client, url: &str, body: Value, expected: StatusCode) -> Value {
    let response = client.post(url).json(&body).send().expect("the request");
    assert_eq!(response.status(), expected, "POST {url} answered {}", response.status());
    response.json().expect("the JSON body")
}

fn patch(client: &Client, url: &str, body: Value) -> Value {
    let response = client.patch(url).json(&body).send().expect("the request");
    assert_eq!(
        response.status(),
        StatusCode::OK,
        "PATCH {url} answered {}",
        response.status()
    );
    response.json().expect("the JSON body")
}

fn upload(client: &Client, base: &str, folder: &str, name: &str, mime: &str, bytes: &[u8]) -> Value {
    let response = upload_response(client, base, folder, name, mime, bytes);
    assert_eq!(
        response.status(),
        StatusCode::CREATED,
        "the upload answered {}",
        response.status()
    );
    response.json().expect("the JSON body")
}

fn upload_response(
    client: &Client,
    base: &str,
    folder: &str,
    name: &str,
    mime: &str,
    bytes: &[u8],
) -> reqwest::blocking::Response {
    let part = multipart::Part::bytes(bytes.to_vec())
        .file_name(name.to_owned())
        .mime_str(mime)
        .expect("the MIME type");
    let form = multipart::Form::new()
        .text("folder", folder.to_owned())
        .part("file", part);
    client
        .post(format!("{base}/cabinet/entries"))
        .multipart(form)
        .send()
        .expect("the upload request")
}

fn text(value: &Value, key: &str) -> String {
    value
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_else(|| panic!("`{key}` is not in {value}"))
        .to_owned()
}

/// Copies a directory tree, for the views and assets in the temporary base path.
fn copy_dir(from: &Path, to: &Path) {
    fs::create_dir_all(to).expect("the directory");
    for entry in fs::read_dir(from).expect("the directory") {
        let entry = entry.expect("the entry");
        let target = to.join(entry.file_name());
        if entry.file_type().expect("the file type").is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).expect("the file");
        }
    }
}
