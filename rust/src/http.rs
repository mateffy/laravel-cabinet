//! The HTTP API that the React components use. Every handler is public, so an app that sets
//! `CABINET_ROUTES=false` can mount them itself with [`routes`], with its own middleware.
//!
//! | Method | Path | Handler |
//! | --- | --- | --- |
//! | `GET` | `/cabinet/folders?path=…&search=…&cursor=…` | [`folders::show`] |
//! | `POST` | `/cabinet/folders` | [`folders::store`] |
//! | `PATCH` | `/cabinet/folders` | [`folders::update`] |
//! | `DELETE` | `/cabinet/folders` | [`folders::destroy`] |
//! | `POST` | `/cabinet/entries` (multipart) | [`entries::store`] |
//! | `POST` | `/cabinet/links` | [`links::store`] |
//! | `GET` | `/cabinet/entries/{id}` | [`entries::show`] |
//! | `PATCH` | `/cabinet/entries/{id}` | [`entries::update`] |
//! | `DELETE` | `/cabinet/entries/{id}` | [`entries::destroy`] |
//! | `POST` | `/cabinet/entries/{id}/duplicates` | [`duplicates::store`] |
//! | `GET` | `/cabinet/entries/{id}/content` | [`contents::show`] |
//! | `GET` | `/cabinet/entries/{id}/download` | [`downloads::show`] |
//! | `GET` | `/cabinet/entries/{id}/variants/{variant}` | [`variants::show`] |
//! | `POST` | `/cabinet/actions/{action}` | [`actions::store`] |
//! | `GET` | `/cabinet/connectors` | [`connectors::index`] |
//! | `GET` | `/cabinet/connections` | [`connections::index`] |
//! | `POST` | `/cabinet/connections` | [`connections::store`] |
//! | `PATCH` | `/cabinet/connections/{id}` | [`connections::update`] |
//! | `DELETE` | `/cabinet/connections/{id}` | [`connections::destroy`] |
//! | `POST` | `/cabinet/connections/{id}/sync` | [`connections::sync`] |
//! | `GET` | `/cabinet/connections/{id}/thumbnails/{item}` | [`thumbnails::show`] |
//! | `POST` | `/cabinet/remote-entries` | [`remote_entries::store`] |
//! | `GET` | `/cabinet/connections/connect/{connector}` | [`oauth::connect`] |
//! | `GET` | `/cabinet/connections/callback/{connector}` | [`oauth::callback`] |

use laravel::container::Registrar;
use laravel::http::middleware::LimitUploads;
use laravel::routing::Router;

use crate::authorize::allow;
use crate::{CabinetConfig, Entry, Error, FolderPath};

pub(crate) fn register(app: &mut Registrar, config: &CabinetConfig) {
    let prefix = config.prefix.clone();
    let upload_limit = usize::try_from(config.max_upload_megabytes).unwrap_or(usize::MAX);
    app.routing().web(move |route| routes(route, &prefix, upload_limit));
}

/// Adds the API's routes to `route` under `prefix`, for apps that set `CABINET_ROUTES=false` and
/// register them themselves, such as inside a group with their own middleware.
///
/// ```ignore
/// route.middleware(Authenticate).group(|route| {
///     cabinet::http::routes(route, "/files", 100);
/// });
/// ```
pub fn routes(route: &mut Router, prefix: &str, upload_megabytes: usize) {
    route.prefix(prefix).group(|route| {
        route.get("/folders", folders::show);
        route.post("/folders", folders::store);
        route.patch("/folders", folders::update);
        route.delete("/folders", folders::destroy);
        route
            .post("/entries", entries::store)
            .middleware(LimitUploads::megabytes(upload_megabytes));
        route.post("/links", links::store);
        route.get("/entries/{id}", entries::show);
        route.patch("/entries/{id}", entries::update);
        route.delete("/entries/{id}", entries::destroy);
        route.post("/entries/{id}/duplicates", duplicates::store);
        route.get("/entries/{id}/content", contents::show);
        route.get("/entries/{id}/download", downloads::show);
        route.get("/entries/{id}/variants/{variant}", variants::show);
        route.post("/actions/{action}", actions::store);
        route.get("/connectors", connectors::index);
        route.get("/connections", connections::index);
        route.post("/connections", connections::store);
        route.patch("/connections/{id}", connections::update);
        route.delete("/connections/{id}", connections::destroy);
        route.post("/connections/{id}/sync", connections::sync);
        route.get("/connections/{id}/thumbnails/{item}", thumbnails::show);
        route.post("/remote-entries", remote_entries::store);
        route.get("/connections/connect/{connector}", oauth::connect);
        route.get("/connections/callback/{connector}", oauth::callback);
    });
}

fn api<T>(result: crate::Result<T>) -> laravel::Result<T> {
    result.map_err(Error::into_laravel)
}

fn parse_path(path: Option<&str>) -> laravel::Result<FolderPath> {
    api(FolderPath::parse(path.unwrap_or("")))
}

async fn find_entry(id: &str) -> laravel::Result<Entry> {
    api(Entry::find_or_fail(id).await)
}

/// Listing, creating, renaming, moving, and deleting folders.
pub mod folders {
    use laravel::prelude::*;

    use super::{allow, api, parse_path};
    use crate::authorize::Action;
    use crate::listing::{FolderInfo, folder_info};
    use crate::registry::registry;
    use crate::{Error, Folder, Listing};

    /// The query of [`show`] and [`destroy`].
    #[laravel::query]
    #[derive(Debug)]
    pub struct FolderQuery {
        path: Option<String>,
        search: Option<String>,
        cursor: Option<String>,
    }

    /// `GET /folders?path=…&search=…&cursor=…`: what the folder holds. Folders of cabinet have one
    /// page; `cursor` is for the remote files of mounts.
    pub async fn show(Query(query): Query<FolderQuery>, request: Request) -> laravel::Result<Json<Listing>> {
        let path = parse_path(query.path.as_deref())?;
        allow(&request, Action::View, &path, None).await?;
        Ok(Json(api(crate::listing::list(
            &path,
            query.search.as_deref(),
            query.cursor.as_deref(),
        )
        .await)?))
    }

    /// The body of [`store`].
    #[laravel::input]
    #[derive(Debug)]
    pub struct NewFolder {
        parent: Option<String>,
        name: String,
    }

    /// `POST /folders`: creates the user folder `{ parent, name }`.
    pub async fn store(request: Request) -> laravel::Result<(StatusCode, Json<FolderInfo>)> {
        let input: NewFolder = request.parse()?;
        let parent = parse_path(input.parent.as_deref())?;
        allow(&request, Action::Create, &parent, None).await?;
        let folder = api(Folder::at(parent).create(&input.name).await)?;
        let registry = api(registry().await)?;
        Ok((
            StatusCode::CREATED,
            Json(api(folder_info(&registry, folder.path()).await)?),
        ))
    }

    /// The body of [`update`].
    #[laravel::input]
    #[derive(Debug)]
    pub struct UpdateFolder {
        path: String,
        name: Option<String>,
        parent: Option<String>,
    }

    /// `PATCH /folders`: renames `{ path, name }` or moves `{ path, parent }` a user folder.
    pub async fn update(request: Request) -> laravel::Result<Json<FolderInfo>> {
        let input: UpdateFolder = request.parse()?;
        let path = parse_path(Some(&input.path))?;
        allow(&request, Action::Update, &path, None).await?;
        let mut folder = Folder::at(path);
        if input.parent.is_some() || input.name.is_none() {
            let parent = parse_path(input.parent.as_deref())?;
            allow(&request, Action::Create, &parent, None).await?;
            api(folder.move_to(&parent).await)?;
        }
        if let Some(name) = input.name {
            api(folder.rename(&name).await)?;
        }
        let registry = api(registry().await)?;
        Ok(Json(api(folder_info(&registry, folder.path()).await)?))
    }

    /// The body of [`destroy`].
    #[laravel::input]
    #[derive(Debug)]
    pub struct DeleteFolder {
        path: Option<String>,
    }

    /// `DELETE /folders` with `{ path }`: deletes a user folder and everything in it. The path may
    /// also be in the query.
    pub async fn destroy(Query(query): Query<FolderQuery>, request: Request) -> laravel::Result<StatusCode> {
        let from_body = match query.path {
            Some(_) => None,
            None => request.parse::<DeleteFolder>().ok().and_then(|body| body.path),
        };
        let path = parse_path(query.path.as_deref().or(from_body.as_deref()))?;
        if path.is_root() {
            return Err(Error::FixedFolder(String::new()).into_laravel());
        }
        allow(&request, Action::Delete, &path, None).await?;
        api(Folder::at(path).delete().await)?;
        Ok(StatusCode::NO_CONTENT)
    }
}

/// Uploading, showing, renaming, moving, and deleting entries.
pub mod entries {
    use laravel::http::UploadedFile;
    use laravel::prelude::*;
    use laravel::validation::ValidRequest;
    use serde::Serialize;

    use super::{allow, api, find_entry, parse_path};
    use crate::authorize::Action;
    use crate::entry::EntryData;
    use crate::references::ReferenceData;
    use crate::{Contents, Folder};

    /// The multipart body of [`store`].
    #[laravel::input]
    #[validate(anyone)]
    #[derive(Debug)]
    pub struct Upload {
        folder: Option<String>,
        #[validate(required, file)]
        file: UploadedFile,
    }

    /// What [`store`] returns.
    #[derive(Debug, Serialize)]
    pub struct Stored {
        /// The new entry.
        pub entry: EntryData,
        /// The entries that a `single` folder dropped for it.
        pub replaced: Vec<String>,
    }

    /// `POST /entries`: uploads `file` into `folder`.
    pub async fn store(upload: ValidRequest<Upload>) -> laravel::Result<(StatusCode, Json<Stored>)> {
        let (upload, request) = upload.into_parts();
        let folder = parse_path(upload.folder.as_deref())?;
        allow(&request, Action::Create, &folder, None).await?;
        let added = api(Folder::at(folder).add(Contents::Upload(&upload.file)).await)?;
        let entry = api(added.entry.data().await)?;
        Ok((
            StatusCode::CREATED,
            Json(Stored {
                entry,
                replaced: added.replaced,
            }),
        ))
    }

    /// What [`show`] returns.
    #[derive(Debug, Serialize)]
    pub struct Shown {
        /// The entry.
        pub entry: EntryData,
        /// Where it is used: the references of models to it.
        pub references: Vec<ReferenceData>,
    }

    /// `GET /entries/{id}`: the entry, and where it is used.
    pub async fn show(Params(id): Params<String>, request: Request) -> laravel::Result<Json<Shown>> {
        let entry = find_entry(&id).await?;
        allow(&request, Action::View, &entry.folder, Some(&entry)).await?;
        let mut references = Vec::new();
        for reference in api(entry.references().await)? {
            references.push(api(reference.data().await)?);
        }
        Ok(Json(Shown {
            entry: api(entry.data().await)?,
            references,
        }))
    }

    /// The body of [`update`].
    #[laravel::input]
    #[derive(Debug)]
    pub struct UpdateEntry {
        name: Option<String>,
        folder: Option<String>,
        position: Option<i64>,
        #[serde(default)]
        to_root: bool,
    }

    /// `PATCH /entries/{id}`: renames `{ name }`, moves `{ folder }` (or `{ to_root: true }`), or
    /// reorders `{ position }`.
    pub async fn update(Params(id): Params<String>, request: Request) -> laravel::Result<Json<EntryData>> {
        let input: UpdateEntry = request.parse()?;
        let mut entry = find_entry(&id).await?;
        allow(&request, Action::Update, &entry.folder, Some(&entry)).await?;
        let folder = if input.folder.is_some() || input.to_root {
            let folder = parse_path(input.folder.as_deref())?;
            allow(&request, Action::Create, &folder, Some(&entry)).await?;
            Some(folder)
        } else {
            None
        };
        api(entry
            .change(input.name.as_deref(), folder.as_ref(), input.position)
            .await)?;
        Ok(Json(api(entry.data().await)?))
    }

    /// `DELETE /entries/{id}`: a 409 when a model uses the entry in a role that restricts
    /// deletion.
    pub async fn destroy(Params(id): Params<String>, request: Request) -> laravel::Result<StatusCode> {
        let entry = find_entry(&id).await?;
        allow(&request, Action::Delete, &entry.folder, Some(&entry)).await?;
        api(entry.delete().await)?;
        Ok(StatusCode::NO_CONTENT)
    }
}

/// Adding links: anything a registered source recognizes.
pub mod links {
    use laravel::prelude::*;

    use super::{allow, api, parse_path};
    use crate::authorize::Action;
    use crate::{Contents, Folder};

    /// The body of [`store`].
    #[laravel::input]
    #[derive(Debug)]
    pub struct NewLink {
        folder: Option<String>,
        url: String,
        name: Option<String>,
    }

    /// `POST /links`: adds `{ folder, url, name? }`, such as a YouTube link or a `spotify:` URI.
    pub async fn store(request: Request) -> laravel::Result<(StatusCode, Json<super::entries::Stored>)> {
        let input: NewLink = request.parse()?;
        let folder = parse_path(input.folder.as_deref())?;
        allow(&request, Action::Create, &folder, None).await?;
        let added = api(Folder::at(folder)
            .add(Contents::Url {
                url: input.url,
                name: input.name,
            })
            .await)?;
        let entry = api(added.entry.data().await)?;
        Ok((
            StatusCode::CREATED,
            Json(super::entries::Stored {
                entry,
                replaced: added.replaced,
            }),
        ))
    }
}

/// Duplicating entries, with copies of their files.
pub mod duplicates {
    use laravel::prelude::*;

    use super::{allow, api, find_entry, parse_path};
    use crate::authorize::Action;
    use crate::entry::EntryData;

    /// The body of [`store`].
    #[laravel::input]
    #[derive(Debug)]
    pub struct NewDuplicate {
        folder: Option<String>,
    }

    /// `POST /entries/{id}/duplicates`: a new entry in `{ folder }`, or in the entry's own folder,
    /// with a copy of the bytes.
    pub async fn store(Params(id): Params<String>, request: Request) -> laravel::Result<(StatusCode, Json<EntryData>)> {
        let input: NewDuplicate = request.parse()?;
        let entry = find_entry(&id).await?;
        allow(&request, Action::View, &entry.folder, Some(&entry)).await?;
        let folder = match input.folder {
            Some(folder) => parse_path(Some(&folder))?,
            None => entry.folder.clone(),
        };
        allow(&request, Action::Create, &folder, None).await?;
        let duplicate = api(entry.duplicate_to(&folder).await)?;
        Ok((StatusCode::CREATED, Json(api(duplicate.data().await)?)))
    }
}

/// Serving files inline.
pub mod contents {
    use laravel::http::HeaderValue;
    use laravel::prelude::*;

    use super::{allow, api, find_entry};
    use crate::Error;
    use crate::authorize::Action;

    /// `GET /entries/{id}/content`: the file, inline, with byte ranges, and with
    /// `X-Content-Type-Options: nosniff`, so browsers keep the safe type.
    pub async fn show(Params(id): Params<String>, request: Request) -> laravel::Result<Response> {
        let entry = find_entry(&id).await?;
        allow(&request, Action::View, &entry.folder, Some(&entry)).await?;
        let file = entry
            .file
            .as_ref()
            .ok_or_else(|| Error::EntryNotFound(id.clone()).into_laravel())?;
        let mime = safe_inline_type(&file.mime);
        let mut response = api(file.disk())?
            .response(&file.path)?
            .name(entry.name.clone())
            .content_type(mime)
            .into_response();
        response
            .headers_mut()
            .insert("x-content-type-options", HeaderValue::from_static("nosniff"));
        Ok(response)
    }

    /// Types a browser may show inline. Others, such as HTML and SVG, could run scripts on the
    /// app's origin, so they are sent as plain bytes.
    fn safe_inline_type(mime: &str) -> String {
        let base = mime.split(';').next().unwrap_or(mime).trim().to_ascii_lowercase();
        let safe = (base.starts_with("image/") && base != "image/svg+xml")
            || base.starts_with("video/")
            || base.starts_with("audio/")
            || base == "application/pdf"
            || base == "text/plain"
            || base == "text/csv";
        if safe {
            base
        } else {
            "application/octet-stream".to_owned()
        }
    }
}

/// Serving files as downloads.
pub mod downloads {
    use laravel::prelude::*;
    use laravel::storage::FileResponse;

    use super::{allow, api, find_entry};
    use crate::Error;
    use crate::authorize::Action;

    /// `GET /entries/{id}/download`: the file, as a download with the entry's name.
    pub async fn show(Params(id): Params<String>, request: Request) -> laravel::Result<FileResponse> {
        let entry = find_entry(&id).await?;
        allow(&request, Action::View, &entry.folder, Some(&entry)).await?;
        let file = entry
            .file
            .as_ref()
            .ok_or_else(|| Error::EntryNotFound(id.clone()).into_laravel())?;
        Ok(api(file.disk())?.download(&file.path)?.name(entry.name.clone()))
    }
}

/// Serving image variants.
pub mod variants {
    use laravel::prelude::*;

    use super::{allow, api, find_entry};
    use crate::authorize::Action;
    use crate::registry::registry;

    /// `GET /entries/{id}/variants/{variant}`: the variant, made on the first request by a
    /// transformer that works in the app, or a redirect to where it is.
    pub async fn show(Params((id, variant)): Params<(String, String)>, request: Request) -> laravel::Result<Response> {
        let mut entry = find_entry(&id).await?;
        allow(&request, Action::View, &entry.folder, Some(&entry)).await?;
        let registry = api(registry().await)?;
        let definition = api(registry.variant(&variant))?.clone();
        if let Some(transformer) = registry.transformer.as_ref()
            && transformer.makes_files()
            && entry.kind == crate::Kind::Image
            && let Some(made) = api(crate::transform::ensure(&registry, &mut entry, &definition, transformer).await)?
            && let Some(file) = &entry.file
        {
            let response = api(file.disk())?
                .response(&made.path)?
                .name(format!("{}-{}", definition.name, entry.name))
                .content_type(made.mime.clone());
            return Ok(response.into_response());
        }
        match api(crate::entry::variant_url(&registry, &entry, &variant).await)? {
            Some(url) if !url.contains(&format!("/variants/{variant}")) => Ok(Redirect::to(url).into_response()),
            _ => match api(entry.url_original().await)? {
                Some(url) => Ok(Redirect::to(url).into_response()),
                None => Err(laravel::abort(404)),
            },
        }
    }
}

/// Running server actions.
pub mod actions {
    use laravel::prelude::*;
    use serde::Serialize;
    use serde_json::Value;

    use super::api;
    use crate::Entry;
    use crate::entry::EntryData;
    use crate::registry::registry;

    /// The body of [`store`].
    #[laravel::input]
    #[derive(Debug)]
    pub struct RunAction {
        entries: Vec<String>,
        #[serde(default)]
        input: Value,
    }

    /// What [`store`] returns.
    #[derive(Debug, Serialize)]
    pub struct ActionResultData {
        /// A message to show.
        pub message: Option<String>,
        /// Whether the browser lists the folder again.
        pub refresh: bool,
        /// A URL to download.
        pub download_url: Option<String>,
        /// A URL to open.
        pub redirect_url: Option<String>,
        /// The entries that the action made or changed.
        pub entries: Vec<EntryData>,
    }

    /// `POST /actions/{action}` with `{ entries: [id…], input? }`: runs the server action.
    pub async fn store(Params(action): Params<String>, request: Request) -> laravel::Result<Json<ActionResultData>> {
        let input: RunAction = request.parse()?;
        let registry = api(registry().await)?;
        let action = registry
            .action(&action)
            .ok_or_else(|| laravel::abort_with(404, format!("no action `{action}`")))?;
        let entries = api(Entry::find_existing(&input.entries).await)?;
        let result = action.run(&request, entries, input.input).await?;
        let mut entries = Vec::with_capacity(result.entries.len());
        for entry in &result.entries {
            entries.push(api(entry.data().await)?);
        }
        Ok(Json(ActionResultData {
            message: result.message,
            refresh: result.refresh,
            download_url: result.download_url,
            redirect_url: result.redirect_url,
            entries,
        }))
    }
}

/// Listing the connectors that the app registered.
pub mod connectors {
    use laravel::prelude::*;

    use super::{allow, api};
    use crate::FolderPath;
    use crate::authorize::Action;
    use crate::connectors::ConnectorInfo;
    use crate::registry::registry;

    /// `GET /connectors`: the connectors, with the fields of their connect form.
    pub async fn index(request: Request) -> laravel::Result<Json<Vec<ConnectorInfo>>> {
        allow(&request, Action::View, &FolderPath::root(), None).await?;
        let registry = api(registry().await)?;
        Ok(Json(
            registry.connectors.iter().map(|connector| connector.info()).collect(),
        ))
    }
}

/// Listing, adding, changing, removing, and syncing connections.
pub mod connections {
    use laravel::prelude::*;
    use laravel::validation::InvalidInput;
    use serde_json::{Map, Value};

    use super::{allow, api, parse_path};
    use crate::Folder;
    use crate::authorize::Action;
    use crate::authorize::allow_connection;
    use crate::connection::{Connection, ConnectionData, NewConnection, SyncPolicy};
    use crate::registry::registry;

    /// The body of [`store`].
    #[laravel::input]
    #[derive(Debug)]
    pub struct NewConnectionInput {
        connector: String,
        name: String,
        mount: String,
        #[serde(default)]
        config: Map<String, Value>,
        #[serde(default)]
        credentials: Map<String, Value>,
        rules: Option<Value>,
        policy: Option<Value>,
    }

    /// `GET /connections`: every connection, without credentials.
    pub async fn index(request: Request) -> laravel::Result<Json<Vec<ConnectionData>>> {
        allow(&request, Action::Manage, &crate::FolderPath::root(), None).await?;
        let mut data = Vec::new();
        for connection in api(Connection::all().await)? {
            data.push(api(connection.data().await)?);
        }
        Ok(Json(data))
    }

    /// `POST /connections` with `{ connector, name, mount, config, credentials, rules?, policy? }`:
    /// makes a connection. Credentials are encrypted before they are stored.
    pub async fn store(request: Request) -> laravel::Result<(StatusCode, Json<ConnectionData>)> {
        let input: NewConnectionInput = request.parse()?;
        let registry = api(registry().await)?;
        let connector = registry
            .connector(&input.connector)
            .map_err(crate::Error::into_laravel)?;
        let mount = parse_path(Some(&input.mount))?;
        allow(&request, Action::Manage, &mount, None).await?;
        check_fields(&connector.info(), &input.config, &input.credentials)?;

        let new = NewConnection {
            connector: input.connector,
            name: input.name,
            mount: input.mount,
            owner: None,
            config: input.config,
            credentials: input.credentials,
            rules: input.rules.map(serde_json::from_value).transpose()?,
            policy: input
                .policy
                .map(serde_json::from_value::<SyncPolicy>)
                .transpose()?
                .unwrap_or_default(),
        };
        let connection = api(Connection::create(new).await)?;
        Ok((StatusCode::CREATED, Json(api(connection.data().await)?)))
    }

    /// `PATCH /connections/{id}` with `{ name?, rules?, policy? }`. A `rules` of `null` clears the
    /// mount's rules.
    pub async fn update(Params(id): Params<String>, request: Request) -> laravel::Result<Json<ConnectionData>> {
        let mut connection = api(Connection::find_or_fail(&id).await)?;
        allow_connection(&request, Action::Manage, &connection, None).await?;
        let body: Value = request.parse()?;
        let name = body.get("name").and_then(Value::as_str);
        let rules = match body.get("rules") {
            None => None,
            Some(Value::Null) => Some(None),
            Some(value) => Some(Some(serde_json::from_value(value.clone())?)),
        };
        let policy = body
            .get("policy")
            .filter(|policy| !policy.is_null())
            .map(|policy| serde_json::from_value::<SyncPolicy>(policy.clone()))
            .transpose()?;
        api(connection.update(name, rules, policy).await)?;
        Ok(Json(api(connection.data().await)?))
    }

    /// The body of [`destroy`].
    #[laravel::input]
    #[derive(Debug)]
    pub struct DeleteConnection {
        #[serde(default)]
        delete_entries: bool,
    }

    /// `DELETE /connections/{id}` with `{ delete_entries? }`: removes the connection. Its entries
    /// become local entries, or are deleted when the call asks for it.
    pub async fn destroy(Params(id): Params<String>, request: Request) -> laravel::Result<StatusCode> {
        let connection = api(Connection::find_or_fail(&id).await)?;
        allow_connection(&request, Action::Manage, &connection, None).await?;
        let input: DeleteConnection = request.parse().unwrap_or(DeleteConnection { delete_entries: false });
        api(connection.delete(input.delete_entries).await)?;
        Ok(StatusCode::NO_CONTENT)
    }

    /// `POST /connections/{id}/sync`: queues a sync of the connection and answers 202.
    pub async fn sync(Params(id): Params<String>, request: Request) -> laravel::Result<StatusCode> {
        let connection = api(Connection::find_or_fail(&id).await)?;
        allow_connection(&request, Action::Manage, &connection, None).await?;
        crate::sync::SyncConnection { connection_id: id }.dispatch().await?;
        Ok(StatusCode::ACCEPTED)
    }

    /// The required fields of the connector, with the keys that the React package shows errors
    /// under.
    fn check_fields(
        info: &crate::connectors::ConnectorInfo,
        config: &Map<String, Value>,
        credentials: &Map<String, Value>,
    ) -> laravel::Result<()> {
        let mut errors = InvalidInput::new();
        for field in &info.config {
            if field.required && !has_value(config, &field.name) {
                errors.add(format!("config.{}", field.name), format!("{} is required", field.label));
            }
        }
        for field in &info.credentials {
            if field.required && !has_value(credentials, &field.name) {
                errors.add(
                    format!("credentials.{}", field.name),
                    format!("{} is required", field.label),
                );
            }
        }
        if errors.errors().is_empty() {
            Ok(())
        } else {
            Err(errors.into())
        }
    }

    fn has_value(values: &Map<String, Value>, name: &str) -> bool {
        values
            .get(name)
            .is_some_and(|value| !value.is_null() && value.as_str() != Some(""))
    }

    /// The mount of a connection, for the routes that need a folder.
    #[allow(dead_code, reason = "kept for handlers that resolve a mount themselves")]
    pub(crate) fn mount_of(connection: &Connection) -> Folder {
        Folder::at(connection.mount.clone())
    }
}

/// Connector thumbnails.
pub mod thumbnails {
    use laravel::prelude::*;

    use super::api;
    use crate::Error;
    use crate::authorize::Action;
    use crate::authorize::allow_connection;
    use crate::connection::Connection;
    use crate::connectors::Connect;
    use crate::registry::registry;

    /// The query of [`show`].
    #[laravel::query]
    #[derive(Debug)]
    pub struct ThumbnailQuery {
        size: Option<u32>,
    }

    /// `GET /connections/{id}/thumbnails/{item}?size=…`: the connector's thumbnail, cached for one
    /// day. Page views never call the remote system; they use this URL.
    pub async fn show(
        Params((id, item)): Params<(String, String)>,
        Query(query): Query<ThumbnailQuery>,
        request: Request,
    ) -> laravel::Result<Response> {
        let connection = api(Connection::find_or_fail(&id).await)?;
        allow_connection(&request, Action::View, &connection, None).await?;
        let registry = api(registry().await)?;
        let connector = registry.connector(&connection.connector).map_err(Error::into_laravel)?;
        if !connector.capabilities().thumbnails {
            return Err(laravel::abort(404));
        }
        let size = query.size.unwrap_or(128);
        let key = format!("cabinet:connections:{id}:thumbnail:{item}:{size}");
        if let Ok(Some(bytes)) = laravel::cache::get::<Vec<u8>>(&key).await {
            return Ok(thumbnail_response(bytes));
        }
        let connect = Connect::of(&connection);
        let Some(bytes) = connector
            .thumbnail(&connect, &item, query.size)
            .await
            .map_err(Error::into_laravel)?
        else {
            return Err(laravel::abort(404));
        };
        let _ = laravel::cache::put(&key, &bytes, 1.days()).await;
        Ok(thumbnail_response(bytes))
    }

    fn thumbnail_response(bytes: Vec<u8>) -> Response {
        let mime = crate::file::sniff(&bytes).unwrap_or("image/jpeg");
        Response::new(bytes)
            .with_header("content-type", mime)
            .with_header("cache-control", "public, max-age=86400")
    }
}

/// Using a remote file.
pub mod remote_entries {
    use laravel::prelude::*;

    use super::{allow, api, parse_path};
    use crate::Folder;
    use crate::authorize::Action;
    use crate::connection::Connection;

    /// The body of [`store`].
    #[laravel::input]
    #[derive(Debug)]
    pub struct NewRemoteEntry {
        connection: String,
        item: String,
        folder: Option<String>,
    }

    /// `POST /remote-entries` with `{ connection, item, folder? }`: makes an entry of a remote
    /// file, in `folder` or at the mount root, and queues the copy of its bytes.
    pub async fn store(request: Request) -> laravel::Result<(StatusCode, Json<super::entries::Stored>)> {
        let input: NewRemoteEntry = request.parse()?;
        let connection = api(Connection::find_or_fail(&input.connection).await)?;
        let folder = match input.folder.as_deref() {
            Some(folder) => parse_path(Some(folder))?,
            None => connection.mount.clone(),
        };
        allow(&request, Action::Create, &folder, None).await?;
        let entry = api(crate::remote::use_remote(&Folder::at(folder), &connection, &input.item).await)?;
        Ok((
            StatusCode::CREATED,
            Json(super::entries::Stored {
                entry: api(entry.data().await)?,
                replaced: Vec::new(),
            }),
        ))
    }
}

/// Connecting an account through OAuth.
pub mod oauth {
    use laravel::prelude::*;

    use super::{allow, api, parse_path};
    use crate::authorize::Action;
    use crate::connection::{Connection, NewConnection};
    use crate::connectors::oauth::{sign_state, verify_state};
    use crate::registry::registry;
    use crate::{CabinetConfig, Error};

    /// The query of [`connect`].
    #[laravel::query]
    #[derive(Debug)]
    pub struct ConnectQuery {
        name: Option<String>,
        mount: Option<String>,
    }

    /// `GET /connections/connect/{connector}?name=…&mount=…`: redirects to the provider, with a
    /// signed state that works for ten minutes.
    pub async fn connect(
        Params(connector): Params<String>,
        Query(query): Query<ConnectQuery>,
        request: Request,
    ) -> laravel::Result<Redirect> {
        let registry = api(registry().await)?;
        let connector = registry.connector(&connector).map_err(Error::into_laravel)?;
        let flow = connector.oauth().ok_or_else(|| {
            Error::Rejected(format!("`{}` doesn't connect through OAuth", connector.name())).into_laravel()
        })?;
        let Some(mount) = query.mount.filter(|mount| !mount.trim().is_empty()) else {
            return Err(Error::Rejected("give the connection a mount".to_owned()).into_laravel());
        };
        let name = query.name.unwrap_or_else(|| connector.info().label.to_owned());
        let mount = parse_path(Some(&mount))?;
        allow(&request, Action::Manage, &mount, None).await?;
        let state = api(sign_state(&crate::connectors::oauth::new_params(
            connector.name(),
            &name,
            mount.as_str(),
            None,
        )))?;
        Ok(Redirect::to(
            flow.authorize_url(&callback_url(connector.name()), &state)?,
        ))
    }

    /// The query of [`callback`].
    #[laravel::query]
    #[derive(Debug)]
    pub struct CallbackQuery {
        code: Option<String>,
        state: Option<String>,
        error: Option<String>,
        error_description: Option<String>,
    }

    /// `GET /connections/callback/{connector}`: exchanges the code, stores the connection, and
    /// redirects to `CABINET_CONNECTED_URL`.
    pub async fn callback(
        Params(connector): Params<String>,
        Query(query): Query<CallbackQuery>,
        _: Request,
    ) -> laravel::Result<Redirect> {
        if let Some(error) = query.error.as_deref() {
            let message = query.error_description.as_deref().unwrap_or(error);
            return Err(Error::Rejected(format!("the provider refused: {message}")).into_laravel());
        }
        let state = query
            .state
            .as_deref()
            .ok_or_else(|| Error::Rejected("the callback has no state".to_owned()).into_laravel())?;
        let params = api(verify_state(state))?;
        if params.connector != connector {
            return Err(Error::Rejected("the callback is for another connector".to_owned()).into_laravel());
        }
        let registry = api(registry().await)?;
        let registered = registry.connector(&connector).map_err(Error::into_laravel)?;
        let flow = registered
            .oauth()
            .ok_or_else(|| Error::Rejected(format!("`{connector}` doesn't connect through OAuth")).into_laravel())?;
        let code = query
            .code
            .as_deref()
            .ok_or_else(|| Error::Rejected("the callback has no code".to_owned()).into_laravel())?;
        let credentials = flow
            .exchange(code, &callback_url(&connector))
            .await
            .map_err(Error::into_laravel)?;
        let owner = match (params.owner_type, params.owner_key) {
            (Some(owner_type), Some(owner_key)) => Some((owner_type, owner_key)),
            _ => None,
        };
        api(Connection::create(NewConnection {
            connector: connector.clone(),
            name: params.name,
            mount: params.mount,
            owner,
            config: serde_json::Map::new(),
            credentials,
            rules: None,
            policy: crate::connection::SyncPolicy::default(),
        })
        .await)?;
        Ok(Redirect::to(CabinetConfig::current().connected_url.clone()))
    }

    /// The absolute URL of a connector's callback route.
    fn callback_url(connector: &str) -> String {
        let config = CabinetConfig::current();
        laravel::url::to(&crate::entry::api_url(
            &config,
            &format!("connections/callback/{connector}"),
        ))
    }
}
