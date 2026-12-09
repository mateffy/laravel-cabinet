//! The HTTP API that the React components use. Every handler is public, so an app that sets
//! `CABINET_ROUTES=false` can mount them itself, with its own middleware.
//!
//! | Method | Path | Handler |
//! | --- | --- | --- |
//! | `GET` | `/cabinet/folders?path=…&search=…` | [`folders::show`] |
//! | `POST` | `/cabinet/folders` | [`folders::store`] |
//! | `PATCH` | `/cabinet/folders` | [`folders::update`] |
//! | `DELETE` | `/cabinet/folders?path=…` | [`folders::destroy`] |
//! | `POST` | `/cabinet/entries` (multipart) | [`entries::store`] |
//! | `POST` | `/cabinet/links` | [`links::store`] |
//! | `GET` | `/cabinet/entries/{id}` | [`entries::show`] |
//! | `PATCH` | `/cabinet/entries/{id}` | [`entries::update`] |
//! | `DELETE` | `/cabinet/entries/{id}` | [`entries::destroy`] |
//! | `POST` | `/cabinet/entries/{id}/copies` | [`copies::store`] |
//! | `GET` | `/cabinet/entries/{id}/content` | [`contents::show`] |
//! | `GET` | `/cabinet/entries/{id}/download` | [`downloads::show`] |
//! | `GET` | `/cabinet/entries/{id}/variants/{variant}` | [`variants::show`] |

use laravel::container::Registrar;
use laravel::http::Request;
use laravel::http::middleware::LimitUploads;
use laravel::routing::Router;

use crate::authorize::{Action, Target, TargetEntry};
use crate::registry::registry;
use crate::{CabinetConfig, Entry, Error, FolderPath};

pub(crate) fn register(app: &mut Registrar, config: &CabinetConfig) {
    let prefix = config.prefix.clone();
    let upload_limit = usize::try_from(config.max_upload_megabytes).unwrap_or(usize::MAX);
    app.routing().web(move |route| routes(route, &prefix, upload_limit));
}

/// Adds the API's routes to `route` under `prefix`, for apps that register them themselves.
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
        route.post("/entries/{id}/copies", copies::store);
        route.get("/entries/{id}/content", contents::show);
        route.get("/entries/{id}/download", downloads::show);
        route.get("/entries/{id}/variants/{variant}", variants::show);
    });
}

/// Asks the app's authorizer; refuses when there is none.
async fn allow(request: &Request, action: Action, folder: &FolderPath, entry: Option<&Entry>) -> laravel::Result<()> {
    let registry = registry().await.map_err(Error::into_laravel)?;
    let Some(authorizer) = registry.authorizer.as_ref() else {
        return Err(Error::Forbidden.into_laravel());
    };
    let target = Target {
        folder: folder.clone(),
        entry: entry.map(|entry| TargetEntry {
            id: entry.id.clone(),
            kind: entry.kind,
            source: entry.source.clone(),
        }),
    };
    if authorizer.authorize(request, action, target).await? {
        Ok(())
    } else {
        Err(Error::Forbidden.into_laravel())
    }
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
    use serde_json::{Value, json};

    use super::{allow, api, parse_path};
    use crate::authorize::Action;
    use crate::{Error, Folder, Listing};

    /// The query of [`show`] and [`destroy`].
    #[laravel::query]
    #[derive(Debug)]
    pub struct FolderQuery {
        path: Option<String>,
        search: Option<String>,
    }

    /// `GET /folders?path=…&search=…`: what the folder holds.
    pub async fn show(Query(query): Query<FolderQuery>, request: Request) -> laravel::Result<Json<Listing>> {
        let path = parse_path(query.path.as_deref())?;
        allow(&request, Action::View, &path, None).await?;
        Ok(Json(api(crate::listing::list(&path, query.search.as_deref()).await)?))
    }

    /// The body of [`store`].
    #[laravel::input]
    #[derive(Debug)]
    pub struct NewFolder {
        parent: Option<String>,
        name: String,
    }

    /// `POST /folders`: creates a dynamic folder `{ parent, name }`.
    pub async fn store(request: Request) -> laravel::Result<(StatusCode, Json<Value>)> {
        let input: NewFolder = request.parse()?;
        let parent = parse_path(input.parent.as_deref())?;
        allow(&request, Action::Create, &parent, None).await?;
        let folder = api(Folder::at(parent).create(&input.name).await)?;
        Ok((StatusCode::CREATED, Json(json!({ "path": folder.path() }))))
    }

    /// The body of [`update`].
    #[laravel::input]
    #[derive(Debug)]
    pub struct UpdateFolder {
        path: String,
        name: Option<String>,
        parent: Option<String>,
    }

    /// `PATCH /folders`: renames `{ path, name }` or moves `{ path, parent }` a dynamic folder.
    pub async fn update(request: Request) -> laravel::Result<Json<Value>> {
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
        Ok(Json(json!({ "path": folder.path() })))
    }

    /// `DELETE /folders?path=…`: deletes a dynamic folder and everything in it.
    pub async fn destroy(Query(query): Query<FolderQuery>, request: Request) -> laravel::Result<StatusCode> {
        let path = parse_path(query.path.as_deref())?;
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
        /// The other places of the same file, item, or model.
        pub usages: Vec<EntryData>,
    }

    /// `GET /entries/{id}`: the entry, and where else it is used.
    pub async fn show(Params(id): Params<String>, request: Request) -> laravel::Result<Json<Shown>> {
        let entry = find_entry(&id).await?;
        allow(&request, Action::View, &entry.folder, Some(&entry)).await?;
        let mut usages = Vec::new();
        for usage in api(entry.usages().await)? {
            if allow(&request, Action::View, &usage.folder, Some(&usage)).await.is_ok() {
                usages.push(api(usage.data().await)?);
            }
        }
        Ok(Json(Shown {
            entry: api(entry.data().await)?,
            usages,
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
        if input.folder.is_some() || input.to_root {
            let folder = parse_path(input.folder.as_deref())?;
            allow(&request, Action::Create, &folder, Some(&entry)).await?;
            api(entry.move_to(&folder).await)?;
        }
        if let Some(name) = input.name {
            api(entry.rename(&name).await)?;
        }
        if let Some(position) = input.position {
            api(entry.reposition(position).await)?;
        }
        Ok(Json(api(entry.data().await)?))
    }

    /// `DELETE /entries/{id}`.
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

/// Copying entries to other folders.
pub mod copies {
    use laravel::prelude::*;

    use super::{allow, api, find_entry, parse_path};
    use crate::authorize::Action;
    use crate::entry::EntryData;

    /// The body of [`store`].
    #[laravel::input]
    #[derive(Debug)]
    pub struct NewCopy {
        folder: Option<String>,
    }

    /// `POST /entries/{id}/copies`: puts the entry in `{ folder }` too.
    pub async fn store(Params(id): Params<String>, request: Request) -> laravel::Result<(StatusCode, Json<EntryData>)> {
        let input: NewCopy = request.parse()?;
        let entry = find_entry(&id).await?;
        allow(&request, Action::View, &entry.folder, Some(&entry)).await?;
        let folder = parse_path(input.folder.as_deref())?;
        allow(&request, Action::Create, &folder, None).await?;
        let copy = api(entry.copy_to(&folder).await)?;
        Ok((StatusCode::CREATED, Json(api(copy.data().await)?)))
    }
}

/// Serving files inline.
pub mod contents {
    use laravel::prelude::*;
    use laravel::storage::FileResponse;

    use super::{allow, api, find_entry};
    use crate::Error;
    use crate::authorize::Action;

    /// `GET /entries/{id}/content`: the file, inline, with byte ranges.
    pub async fn show(Params(id): Params<String>, request: Request) -> laravel::Result<FileResponse> {
        let entry = find_entry(&id).await?;
        allow(&request, Action::View, &entry.folder, Some(&entry)).await?;
        let file = entry
            .file
            .as_ref()
            .ok_or_else(|| Error::EntryNotFound(id.clone()).into_laravel())?;
        let mime = safe_inline_type(&file.mime);
        Ok(api(file.disk())?
            .response(&file.path)?
            .name(entry.name.clone())
            .content_type(mime))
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
        if let (Some(file), Some(transformer)) = (entry.file.as_mut(), registry.transformer.as_ref())
            && transformer.makes_files()
            && entry.kind == crate::Kind::Image
            && let Some(made) = api(crate::transform::ensure(file, &definition, transformer).await)?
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
