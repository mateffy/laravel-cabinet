//! The HTTP API fixtures of `spec/conformance/api/*.json`, run against the crate's own router.
//!
//! One test per fixture file, each on the fixture app of [`fixture`]. The Rust crate is the
//! reference where the specification says so; where a fixture fails, the difference is a bug in
//! one of the two packages.

#![allow(clippy::too_many_lines, reason = "the runner is one flow for every fixture")]

mod common;
mod fixture;

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use laravel::http::Method;
use laravel::http::client::Attachment;
use laravel::storage;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::{Map, Value};

/// The fixture files, in the order they run.
const FIXTURES: [&str; 9] = [
    "folders.json",
    "entries.json",
    "references.json",
    "listing.json",
    "actions.json",
    "connections.json",
    "remote.json",
    "oauth.json",
    "access.json",
];

fn fixture_path(file: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../spec/conformance/api")
        .join(file)
}

/// Runs one fixture file.
async fn run(app: &Application, file: &str) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let path = fixture_path(file);
    let text = std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let fixture: Value = serde_json::from_str(&text).unwrap_or_else(|error| panic!("{file}: {error}"));
    let steps = fixture["steps"]
        .as_array()
        .unwrap_or_else(|| panic!("{file}: the fixture has no `steps`"));
    let mut captured: BTreeMap<String, Value> = BTreeMap::new();
    for (index, step) in steps.iter().enumerate() {
        let number = index + 1;
        if skipped(step, "rust") {
            continue;
        }
        let request = substitute(&step["request"], &captured);
        let response = send(app, &request, number, file).await;
        let expected = step["status"]
            .as_u64()
            .unwrap_or_else(|| panic!("{file} step {number}: the step has no `status`"));
        let actual = response.status().as_u16();
        assert_eq!(
            u64::from(actual),
            expected,
            "{file} step {number}: {} {} answered {actual}, not {expected}: {}",
            request["method"].as_str().unwrap_or("?"),
            request["path"].as_str().unwrap_or("?"),
            response.text()
        );
        // The captures are read first, so a step may use its own ID in its body.
        if let Some(captures) = step.get("capture").and_then(Value::as_object) {
            let body = response.json();
            for (name, at) in captures {
                let at = at
                    .as_str()
                    .unwrap_or_else(|| panic!("{file} step {number}: capture `{name}` has no path"));
                let value = at_path(&body, at)
                    .unwrap_or_else(|| panic!("{file} step {number}: `{at}` is not in the body: {body}"));
                captured.insert(name.clone(), value.clone());
            }
        }
        if let Some(expected) = step.get("json") {
            let expected = substitute(expected, &captured);
            let body = response.json();
            let subsequences = subsequences(step);
            let mut differences = Vec::new();
            compare(&expected, &body, "$", &subsequences, &mut differences);
            assert!(
                differences.is_empty(),
                "{file} step {number}: the body differs:\n  {}\nexpected: {}\nactual:   {}",
                differences.join("\n  "),
                expected,
                body
            );
        }
        if let Some(expected) = step.get("body").and_then(Value::as_str) {
            let expected = substitute(&Value::String(expected.to_owned()), &captured);
            let expected = expected.as_str().unwrap_or_default();
            let actual = response.text();
            assert_eq!(
                actual, expected,
                "{file} step {number}: the body differs\nactual: {actual:?}"
            );
        }
    }
    Ok(())
}

/// The paths whose arrays allow extra items, from the step's `subsequence` list.
fn subsequences(step: &Value) -> BTreeSet<String> {
    step.get("subsequence")
        .and_then(Value::as_array)
        .map_or_default(|paths| {
            paths
                .iter()
                .filter_map(|path| path.as_str().map(str::to_owned))
                .collect()
        })
}

fn skipped(step: &Value, side: &str) -> bool {
    step.get("skip")
        .and_then(Value::as_array)
        .is_some_and(|skips| skips.iter().any(|skip| skip.as_str() == Some(side)))
}

/// Sends the request of a step.
async fn send(app: &Application, request: &Value, number: usize, file: &str) -> TestResponse {
    let method = request["method"]
        .as_str()
        .unwrap_or_else(|| panic!("{file} step {number}: the request has no `method`"));
    let method = Method::from_bytes(method.to_ascii_uppercase().as_bytes())
        .unwrap_or_else(|_| panic!("{file} step {number}: `{method}` is not a method"));
    let path = request["path"]
        .as_str()
        .unwrap_or_else(|| panic!("{file} step {number}: the request has no `path`"));
    let mut uri = path.to_owned();
    if let Some(query) = request
        .get("query")
        .and_then(Value::as_object)
        .filter(|query| !query.is_empty())
    {
        let mut pairs = url::form_urlencoded::Serializer::new(String::new());
        for (name, value) in query {
            pairs.append_pair(name, &scalar(value));
        }
        uri.push('?');
        uri.push_str(&pairs.finish());
    }
    let mut sender = app.request(method, uri).header("accept", "application/json");
    if let Some(headers) = request.get("headers").and_then(Value::as_object) {
        for (name, value) in headers {
            sender = sender.header(name, scalar(value));
        }
    }
    if let Some(body) = request.get("body") {
        sender = sender.json(body);
    }
    if let Some(multipart) = request.get("multipart") {
        let mut fields = Map::new();
        if let Some(given) = multipart.get("fields").and_then(Value::as_object) {
            for (name, value) in given {
                fields.insert(name.clone(), Value::String(scalar(value)));
            }
        }
        sender = sender.form(fields);
        for (name, file) in files(multipart) {
            let hex = file["content_hex"]
                .as_str()
                .unwrap_or_else(|| panic!("{name}: the fixture file has no `content_hex`"));
            let bytes = hex::decode(hex).unwrap_or_else(|_| panic!("{name}: `{hex}` is not hex"));
            let file_name = file["name"].as_str().unwrap_or("file");
            sender = sender.attach(&name, Attachment::from_data(bytes, file_name));
        }
    }
    sender.await
}

/// The files of a multipart body: `file` is one object or a list of them, under the given name.
fn files(multipart: &Value) -> Vec<(String, Value)> {
    let mut files = Vec::new();
    match multipart.get("file") {
        None => {}
        Some(Value::Array(items)) => {
            for item in items {
                files.push((item["field"].as_str().unwrap_or("file").to_owned(), item.clone()));
            }
        }
        Some(item) => files.push((item["field"].as_str().unwrap_or("file").to_owned(), item.clone())),
    }
    files
}

/// The text of a JSON scalar, for a query or a form field.
fn scalar(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

/// Replaces `{{name}}` in every string with the captured value. A string that is only a name
/// keeps the value's type.
fn substitute(value: &Value, captured: &BTreeMap<String, Value>) -> Value {
    match value {
        Value::String(text) => {
            if let Some(name) = only_name(text) {
                return captured
                    .get(name)
                    .cloned()
                    .unwrap_or_else(|| panic!("`{{{{{name}}}}}` was not captured"));
            }
            let mut out = text.clone();
            for _ in 0..2 {
                for (name, value) in captured {
                    let token = format!("{{{{{name}}}}}");
                    if out.contains(&token) {
                        out = out.replace(&token, &scalar(value));
                    }
                }
            }
            Value::String(out)
        }
        Value::Array(items) => Value::Array(items.iter().map(|item| substitute(item, captured)).collect()),
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(name, value)| (name.clone(), substitute(value, captured)))
                .collect(),
        ),
        other => other.clone(),
    }
}

fn only_name(text: &str) -> Option<&str> {
    text.strip_prefix("{{")?
        .strip_suffix("}}")
        .filter(|name| !name.is_empty() && !name.contains(['{', '}']))
}

/// The value at a dot path in a JSON body, such as `entries.0.id`.
fn at_path<'a>(value: &'a Value, at: &str) -> Option<&'a Value> {
    let mut current = value;
    for segment in at.split('.') {
        current = match current {
            Value::Object(map) => map.get(segment)?,
            Value::Array(items) => items.get(segment.parse::<usize>().ok()?)?,
            _ => return None,
        };
    }
    Some(current)
}

/// Compares an expected body with the answer: the same keys and the same values, after the
/// normalization of `<id>`, `<time>`, `<url>`, `<hash>` and `<any>`.
fn compare(expected: &Value, actual: &Value, at: &str, subsequences: &BTreeSet<String>, differences: &mut Vec<String>) {
    match expected {
        Value::String(pattern) => {
            if !matches_pattern(pattern, actual) {
                differences.push(format!("{at}: expected {pattern}, got {actual}"));
            }
        }
        Value::Object(expected) => {
            let Value::Object(actual) = actual else {
                differences.push(format!("{at}: expected an object, got {actual}"));
                return;
            };
            for (key, value) in expected {
                match actual.get(key) {
                    Some(actual) => compare(value, actual, &format!("{at}.{key}"), subsequences, differences),
                    None => differences.push(format!("{at}.{key}: missing, expected {value}")),
                }
            }
            for key in actual.keys() {
                if !expected.contains_key(key) {
                    differences.push(format!("{at}.{key}: unexpected, got {}", actual[key]));
                }
            }
        }
        Value::Array(expected) => {
            let Value::Array(actual) = actual else {
                differences.push(format!("{at}: expected an array, got {actual}"));
                return;
            };
            if subsequences.contains(at) {
                compare_subsequence(expected, actual, at, subsequences, differences);
                return;
            }
            if expected.len() != actual.len() {
                differences.push(format!("{at}: expected {} items, got {}", expected.len(), actual.len()));
            }
            for (index, value) in expected.iter().enumerate() {
                if let Some(actual) = actual.get(index) {
                    compare(value, actual, &format!("{at}[{index}]"), subsequences, differences);
                }
            }
        }
        other => {
            if other != actual {
                differences.push(format!("{at}: expected {other}, got {actual}"));
            }
        }
    }
}

/// Compares a list that may have extra items: every expected item matches an item of the answer,
/// in order. Used for the lists that a build adds built-in connectors to, such as `GET
/// /connectors` and the `sources` of `refresh`, `copy-to-cabinet` and `detach`.
fn compare_subsequence(
    expected: &[Value],
    actual: &[Value],
    at: &str,
    subsequences: &BTreeSet<String>,
    differences: &mut Vec<String>,
) {
    let mut next = 0;
    for (index, value) in expected.iter().enumerate() {
        let found = (next..actual.len()).find(|candidate| {
            let mut scratch = Vec::new();
            compare(
                value,
                &actual[*candidate],
                &format!("{at}[{candidate}]"),
                subsequences,
                &mut scratch,
            );
            scratch.is_empty()
        });
        match found {
            Some(candidate) => next = candidate + 1,
            None => differences.push(format!("{at}[{index}]: no item of the answer matches {value}")),
        }
    }
}

/// Whether `actual` is the kind of value the pattern names.
fn matches_pattern(pattern: &str, actual: &Value) -> bool {
    let Value::String(text) = actual else {
        return pattern == "<any>";
    };
    match pattern {
        "<any>" => true,
        "<id>" => text.len() == 26 && text.chars().all(|c| c.is_ascii_alphanumeric()),
        "<time>" => is_iso_8601(text),
        "<url>" => text.starts_with("https://") || text.starts_with("http://"),
        "<hash>" => !text.is_empty() && text.chars().all(|c| c.is_ascii_hexdigit()),
        _ => pattern == text,
    }
}

/// An ISO 8601 time in UTC, such as `2026-12-10T09:00:00Z`.
fn is_iso_8601(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == 20
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes[10] == b'T'
        && bytes[13] == b':'
        && bytes[16] == b':'
        && bytes[19] == b'Z'
        && bytes
            .iter()
            .enumerate()
            .filter(|(index, _)| ![4, 7, 10, 13, 16, 19].contains(index))
            .all(|(_, byte)| byte.is_ascii_digit())
}

/// A fixture error that names the file, the step, and the difference.
#[allow(dead_code, reason = "kept for fixture authors")]
fn fail(file: &str, number: usize, message: impl std::fmt::Display) -> ! {
    panic!("{file} step {number}: {message}")
}

#[laravel::test(app = fixture::create)]
async fn folders(app: Application) -> laravel::Result<()> {
    run(&app, "folders.json").await
}

#[laravel::test(app = fixture::create)]
async fn entries(app: Application) -> laravel::Result<()> {
    run(&app, "entries.json").await
}

#[laravel::test(app = fixture::create)]
async fn references(app: Application) -> laravel::Result<()> {
    run(&app, "references.json").await
}

#[laravel::test(app = fixture::create)]
async fn listing(app: Application) -> laravel::Result<()> {
    run(&app, "listing.json").await
}

#[laravel::test(app = fixture::create)]
async fn actions(app: Application) -> laravel::Result<()> {
    run(&app, "actions.json").await
}

#[laravel::test(app = fixture::create)]
async fn connections(app: Application) -> laravel::Result<()> {
    run(&app, "connections.json").await
}

#[laravel::test(app = fixture::create)]
async fn remote(app: Application) -> laravel::Result<()> {
    run(&app, "remote.json").await
}

#[laravel::test(app = fixture::create)]
async fn oauth(app: Application) -> laravel::Result<()> {
    run(&app, "oauth.json").await
}

#[laravel::test(app = fixture::create)]
async fn access(app: Application) -> laravel::Result<()> {
    run(&app, "access.json").await
}

#[test]
fn every_fixture_has_a_test() {
    for file in FIXTURES {
        assert!(fixture_path(file).is_file(), "{file} is missing");
    }
}
