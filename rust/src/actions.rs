//! Server actions: commands in the browser's context menu that run on the server, such as "Send
//! to client". Cabinet has the built-in actions `download`, `rename`, `move`, `duplicate`,
//! `delete`, and `refresh` (links, videos, and records); an app adds its own, and can replace or
//! remove the built-in ones.
//!
//! ```ignore
//! use cabinet::actions::{ActionInput, ActionResult, ServerAction};
//!
//! CabinetServiceProvider::new().action(
//!     ServerAction::new("send-to-client", "Send to client")
//!         .icon("send")
//!         .kinds([Kind::Pdf])
//!         .many()
//!         .input(ActionInput::text("note", "Note"))
//!         .handle(|run| async move {
//!             for entry in &run.entries {
//!                 mail_to_client(entry, run.input_str("note")).await?;
//!             }
//!             Ok(ActionResult::new().message("Sent"))
//!         }),
//! )
//! ```
//!
//! Before the handler runs, the authorizer gets [`Action::Run`] with the
//! action's name, for each entry.

use std::fmt;
use std::future::Future;
use std::marker::PhantomData;
use std::sync::Arc;

use futures::future::BoxFuture;
use laravel::auth::Authenticatable;
use laravel::http::Request;
use serde::Serialize;
use serde_json::Value;

use crate::authorize::{Action, allow};
use crate::{Entry, Error, FolderPath, Kind};

/// An action in the browser's context menu, and the code that runs it.
#[derive(Clone)]
pub struct ServerAction {
    pub(crate) info: ActionInfo,
    pub(crate) folders: Vec<FolderPath>,
    pub(crate) handler: Option<Arc<dyn ActionHandler>>,
    /// For the built-in `refresh`: its sources are all registered sources but `disk`.
    pub(crate) for_items: bool,
    /// For the built-in `copy-to-cabinet` and `detach`: their sources are the connector names.
    pub(crate) for_remote: bool,
}

/// An action as the HTTP API lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(export))]
pub struct ActionInfo {
    /// The unique name, such as `send-to-client`.
    pub name: String,
    /// The text in the menu.
    pub label: String,
    /// An icon name of the React package, or a URL.
    pub icon: Option<String>,
    /// The kinds it works on. Empty means all.
    pub kinds: Vec<Kind>,
    /// The sources it works on. Empty means all.
    pub sources: Vec<String>,
    /// Whether it works on a selection of several entries.
    pub many: bool,
    /// A question to ask before it runs.
    pub confirm: Option<String>,
    /// Whether the browser shows it in red.
    pub danger: bool,
    /// The fields to ask for first.
    pub input: Vec<ActionInput>,
}

/// A field that an action asks for before it runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(export))]
pub struct ActionInput {
    /// The name in the action's input.
    pub name: String,
    /// The text next to the field.
    pub label: String,
    /// The field's type.
    #[serde(rename = "type")]
    pub kind: InputKind,
    /// The options of a `select`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub options: Option<Vec<InputOption>>,
}

/// The type of an [`ActionInput`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(export, rename_all = "snake_case"))]
pub enum InputKind {
    /// One line of text.
    Text,
    /// Several lines of text.
    Textarea,
    /// One of the options.
    Select,
    /// A folder path, picked in the browser.
    Folder,
}

/// An option of a `select` input.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(export))]
pub struct InputOption {
    /// The value in the action's input.
    pub value: String,
    /// The text to show.
    pub label: String,
}

impl ActionInput {
    fn new(name: &str, label: &str, kind: InputKind) -> Self {
        Self {
            name: name.to_owned(),
            label: label.to_owned(),
            kind,
            options: None,
        }
    }

    /// One line of text.
    pub fn text(name: &str, label: &str) -> Self {
        Self::new(name, label, InputKind::Text)
    }

    /// Several lines of text.
    pub fn textarea(name: &str, label: &str) -> Self {
        Self::new(name, label, InputKind::Textarea)
    }

    /// A folder path.
    pub fn folder(name: &str, label: &str) -> Self {
        Self::new(name, label, InputKind::Folder)
    }

    /// One of `options`, as `(value, label)` pairs.
    pub fn select<'a>(name: &str, label: &str, options: impl IntoIterator<Item = (&'a str, &'a str)>) -> Self {
        Self {
            options: Some(
                options
                    .into_iter()
                    .map(|(value, label)| InputOption {
                        value: value.to_owned(),
                        label: label.to_owned(),
                    })
                    .collect(),
            ),
            ..Self::new(name, label, InputKind::Select)
        }
    }
}

/// What a handler gets: the entries and the input.
#[derive(Debug, Clone, PartialEq)]
pub struct ActionRun {
    /// The entries the action runs on, in the order of the request.
    pub entries: Vec<Entry>,
    /// The input, an object with a value for each [`ActionInput`], or `null`.
    pub input: Value,
}

impl ActionRun {
    /// The text input `name`, trimmed, or `None` when it is missing or empty.
    pub fn input_str(&self, name: &str) -> Option<&str> {
        self.input
            .get(name)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
    }
}

/// What an action did, for the browser.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ActionResult {
    /// A message to show.
    pub message: Option<String>,
    /// Whether the browser lists the folder again.
    pub refresh: bool,
    /// A URL to download.
    pub download_url: Option<String>,
    /// A URL to open.
    pub redirect_url: Option<String>,
    /// The entries that the action made or changed.
    pub entries: Vec<Entry>,
}

impl ActionResult {
    /// A result with nothing to show.
    pub fn new() -> Self {
        Self::default()
    }

    /// Shows `message`.
    #[must_use]
    pub fn message(mut self, message: impl Into<String>) -> Self {
        self.message = Some(message.into());
        self
    }

    /// Lists the folder again.
    #[must_use]
    pub fn refresh(mut self) -> Self {
        self.refresh = true;
        self
    }

    /// Downloads `url`.
    #[must_use]
    pub fn download(mut self, url: impl Into<String>) -> Self {
        self.download_url = Some(url.into());
        self
    }

    /// Opens `url`.
    #[must_use]
    pub fn redirect(mut self, url: impl Into<String>) -> Self {
        self.redirect_url = Some(url.into());
        self
    }

    /// Returns these entries, which the action made or changed.
    #[must_use]
    pub fn entries(mut self, entries: Vec<Entry>) -> Self {
        self.entries = entries;
        self
    }
}

/// The code of an action, with the request, for actions that need more than the user.
pub trait ActionHandler: Send + Sync + 'static {
    /// Runs the action.
    fn run<'a>(&'a self, request: &'a Request, run: ActionRun) -> BoxFuture<'a, laravel::Result<ActionResult>>;
}

impl ServerAction {
    /// An action named `name`, with `label` in the menu, for single entries anywhere.
    pub fn new(name: &str, label: &str) -> Self {
        Self {
            info: ActionInfo {
                name: name.to_owned(),
                label: label.to_owned(),
                icon: None,
                kinds: Vec::new(),
                sources: Vec::new(),
                many: false,
                confirm: None,
                danger: false,
                input: Vec::new(),
            },
            folders: Vec::new(),
            handler: None,
            for_items: false,
            for_remote: false,
        }
    }

    /// Its name.
    pub fn name(&self) -> &str {
        &self.info.name
    }

    /// An icon name of the React package, or a URL.
    #[must_use]
    pub fn icon(mut self, icon: &str) -> Self {
        self.info.icon = Some(icon.to_owned());
        self
    }

    /// Shows the action only for these kinds.
    #[must_use]
    pub fn kinds(mut self, kinds: impl IntoIterator<Item = Kind>) -> Self {
        self.info.kinds.extend(kinds);
        self
    }

    /// Shows the action only for entries of these sources, such as `disk`.
    #[must_use]
    pub fn sources<'a>(mut self, sources: impl IntoIterator<Item = &'a str>) -> Self {
        self.info.sources.extend(sources.into_iter().map(str::to_owned));
        self
    }

    /// Shows the action only in these folders and the folders inside them. Paths that aren't
    /// valid are left out.
    #[must_use]
    pub fn folders<'a>(mut self, folders: impl IntoIterator<Item = &'a str>) -> Self {
        self.folders
            .extend(folders.into_iter().filter_map(|folder| FolderPath::parse(folder).ok()));
        self
    }

    /// Lets the action work on a selection of several entries.
    #[must_use]
    pub fn many(mut self) -> Self {
        self.info.many = true;
        self
    }

    /// Asks `question` before the action runs.
    #[must_use]
    pub fn confirm(mut self, question: &str) -> Self {
        self.info.confirm = Some(question.to_owned());
        self
    }

    /// Shows the action in red.
    #[must_use]
    pub fn danger(mut self) -> Self {
        self.info.danger = true;
        self
    }

    /// Asks for `input` before the action runs.
    #[must_use]
    pub fn input(mut self, input: ActionInput) -> Self {
        self.info.input.push(input);
        self
    }

    /// Runs `handler` with the entries and the input.
    #[must_use]
    pub fn handle<F, Fut>(self, handler: F) -> Self
    where
        F: Fn(ActionRun) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = laravel::Result<ActionResult>> + Send + 'static,
    {
        self.handler(Plain(handler))
    }

    /// Runs `handler` with the logged-in user of type `U`, or `None` for a guest, and the
    /// entries and the input.
    #[must_use]
    pub fn handle_as<U, F, Fut>(self, handler: F) -> Self
    where
        U: Authenticatable,
        F: Fn(Option<U>, ActionRun) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = laravel::Result<ActionResult>> + Send + 'static,
    {
        self.handler(WithUser {
            handler,
            user: PhantomData::<fn() -> U>,
        })
    }

    /// Runs `handler`, which gets the request.
    #[must_use]
    pub fn handler(mut self, handler: impl ActionHandler) -> Self {
        self.handler = Some(Arc::new(handler));
        self
    }

    /// Whether the action shows in `folder`.
    pub(crate) fn shows_in(&self, folder: &FolderPath) -> bool {
        self.folders.is_empty() || self.folders.iter().any(|prefix| folder.is_within(prefix))
    }

    /// Why the action can't run on `entry`, if it can't.
    fn refuses(&self, entry: &Entry) -> Option<String> {
        let applies = self.shows_in(&entry.folder)
            && (self.info.kinds.is_empty() || self.info.kinds.contains(&entry.kind))
            && (self.info.sources.is_empty() || self.info.sources.contains(&entry.source));
        (!applies).then(|| format!("the action `{}` doesn't work on `{}`", self.info.name, entry.name))
    }

    /// Checks and runs the action for a request.
    pub(crate) async fn run(
        &self,
        request: &Request,
        entries: Vec<Entry>,
        input: Value,
    ) -> laravel::Result<ActionResult> {
        if entries.is_empty() {
            return Err(Error::Rejected("choose at least one entry".to_owned()).into_laravel());
        }
        if entries.len() > 1 && !self.info.many {
            return Err(
                Error::Rejected(format!("the action `{}` works on one entry at a time", self.info.name)).into_laravel(),
            );
        }
        for entry in &entries {
            if let Some(reason) = self.refuses(entry) {
                return Err(Error::Rejected(reason).into_laravel());
            }
            allow(request, Action::Run(self.info.name.clone()), &entry.folder, Some(entry)).await?;
        }
        let Some(handler) = &self.handler else {
            return Err(laravel::Error::msg(format!(
                "the action `{}` has no handler",
                self.info.name
            )));
        };
        handler.run(request, ActionRun { entries, input }).await
    }
}

impl fmt::Debug for ServerAction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ServerAction")
            .field("info", &self.info)
            .field("folders", &self.folders)
            .field("handler", &self.handler.is_some())
            .field("for_items", &self.for_items)
            .field("for_remote", &self.for_remote)
            .finish()
    }
}

struct Plain<F>(F);

impl<F, Fut> ActionHandler for Plain<F>
where
    F: Fn(ActionRun) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = laravel::Result<ActionResult>> + Send + 'static,
{
    fn run<'a>(&'a self, _: &'a Request, run: ActionRun) -> BoxFuture<'a, laravel::Result<ActionResult>> {
        Box::pin((self.0)(run))
    }
}

struct WithUser<U, F> {
    handler: F,
    user: PhantomData<fn() -> U>,
}

impl<U, F, Fut> ActionHandler for WithUser<U, F>
where
    U: Authenticatable,
    F: Fn(Option<U>, ActionRun) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = laravel::Result<ActionResult>> + Send + 'static,
{
    fn run<'a>(&'a self, request: &'a Request, run: ActionRun) -> BoxFuture<'a, laravel::Result<ActionResult>> {
        Box::pin(async move {
            let user = request.user::<U>().await?;
            (self.handler)(user, run).await
        })
    }
}

/// The built-in actions.
pub(crate) fn built_in() -> Vec<ServerAction> {
    vec![
        ServerAction::new("download", "Download")
            .icon("download")
            .sources(["disk"])
            .handler(BuiltIn::Download),
        ServerAction::new("rename", "Rename")
            .icon("rename")
            .input(ActionInput::text("name", "Name"))
            .handler(BuiltIn::Rename),
        ServerAction::new("move", "Move")
            .icon("move")
            .many()
            .input(ActionInput::folder("folder", "Folder"))
            .handler(BuiltIn::Move),
        ServerAction::new("duplicate", "Duplicate")
            .icon("duplicate")
            .many()
            .input(ActionInput::folder("folder", "Folder"))
            .handler(BuiltIn::Duplicate),
        ServerAction::new("delete", "Delete")
            .icon("trash")
            .many()
            .confirm("Delete the selected entries?")
            .danger()
            .handler(BuiltIn::Delete),
        ServerAction {
            for_items: true,
            ..ServerAction::new("refresh", "Refresh")
                .icon("refresh")
                .many()
                .handler(BuiltIn::Refresh)
        },
        ServerAction {
            for_remote: true,
            ..ServerAction::new("copy-to-cabinet", "Copy to cabinet")
                .icon("copy")
                .many()
                .input(ActionInput::folder("folder", "Folder"))
                .handler(BuiltIn::CopyToCabinet)
        },
        ServerAction {
            for_remote: true,
            ..ServerAction::new("detach", "Detach")
                .icon("detach")
                .many()
                .confirm("Turn these remote files into local files?")
                .handler(BuiltIn::Detach)
        },
    ]
}

/// The built-in actions do what the matching routes do, with the same checks.
#[derive(Debug, Clone, Copy)]
enum BuiltIn {
    Download,
    Rename,
    Move,
    Duplicate,
    Delete,
    Refresh,
    CopyToCabinet,
    Detach,
}

impl ActionHandler for BuiltIn {
    fn run<'a>(&'a self, request: &'a Request, run: ActionRun) -> BoxFuture<'a, laravel::Result<ActionResult>> {
        Box::pin(async move { self.run_now(request, run).await })
    }
}

impl BuiltIn {
    async fn run_now(self, request: &Request, run: ActionRun) -> laravel::Result<ActionResult> {
        let api = |result: crate::Result<()>| result.map_err(Error::into_laravel);
        let folder_input = || FolderPath::parse(run.input_str("folder").unwrap_or("")).map_err(Error::into_laravel);
        let mut changed = Vec::new();
        match self {
            Self::Download => {
                let entry = &run.entries[0];
                allow(request, Action::View, &entry.folder, Some(entry)).await?;
                let url = entry.download_url().await.map_err(Error::into_laravel)?;
                return Ok(ActionResult {
                    download_url: url,
                    ..ActionResult::default()
                });
            }
            Self::Rename => {
                let mut entry = run.entries[0].clone();
                allow(request, Action::Update, &entry.folder, Some(&entry)).await?;
                let name = run
                    .input_str("name")
                    .ok_or_else(|| Error::Rejected("give a name".to_owned()).into_laravel())?;
                api(entry.rename(name).await)?;
                changed.push(entry);
            }
            Self::Move => {
                let folder = folder_input()?;
                for mut entry in run.entries.clone() {
                    allow(request, Action::Update, &entry.folder, Some(&entry)).await?;
                    allow(request, Action::Create, &folder, Some(&entry)).await?;
                    api(entry.move_to(&folder).await)?;
                    changed.push(entry);
                }
            }
            Self::Duplicate => {
                for entry in &run.entries {
                    let folder = match run.input_str("folder") {
                        Some(_) => folder_input()?,
                        None => entry.folder.clone(),
                    };
                    allow(request, Action::View, &entry.folder, Some(entry)).await?;
                    allow(request, Action::Create, &folder, None).await?;
                    changed.push(entry.duplicate_to(&folder).await.map_err(Error::into_laravel)?);
                }
            }
            Self::Delete => {
                for entry in &run.entries {
                    allow(request, Action::Delete, &entry.folder, Some(entry)).await?;
                }
                api(crate::folder::delete_all(run.entries).await)?;
            }
            Self::Refresh => {
                for entry in &run.entries {
                    allow(request, Action::Update, &entry.folder, Some(entry)).await?;
                }
                for mut entry in run.entries {
                    if entry.remote.is_some() {
                        if let Some(refreshed) = crate::remote::refresh_entry(&entry.id)
                            .await
                            .map_err(Error::into_laravel)?
                        {
                            changed.push(refreshed);
                        }
                        continue;
                    }
                    entry.refresh().await.map_err(Error::into_laravel)?;
                    changed.push(entry);
                }
            }
            Self::CopyToCabinet => {
                let folder = folder_input()?;
                for entry in &run.entries {
                    allow(request, Action::View, &entry.folder, Some(entry)).await?;
                }
                allow(request, Action::Create, &folder, None).await?;
                let made = crate::remote::copy_to_cabinet(run.entries.clone(), &folder)
                    .await
                    .map_err(Error::into_laravel)?;
                return Ok(ActionResult {
                    refresh: true,
                    entries: made,
                    ..ActionResult::default()
                });
            }
            Self::Detach => {
                for entry in &run.entries {
                    allow(request, Action::Update, &entry.folder, Some(entry)).await?;
                }
                changed = crate::remote::detach_entries(run.entries)
                    .await
                    .map_err(Error::into_laravel)?;
            }
        }
        Ok(ActionResult {
            refresh: true,
            entries: changed,
            ..ActionResult::default()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use laravel::auth::Authenticatable;

    #[derive(Clone)]
    struct TestUser;

    impl Authenticatable for TestUser {
        type Id = i64;

        fn auth_id(&self) -> i64 {
            1
        }

        fn auth_password(&self) -> Option<&laravel::hash::PasswordHash> {
            None
        }

        fn remember_token(&self) -> Option<&str> {
            None
        }
    }

    #[test]
    fn the_test_user_answers() {
        assert_eq!(TestUser.auth_id(), 1);
        assert!(TestUser.auth_password().is_none());
        assert!(TestUser.remember_token().is_none());
    }

    #[test]
    fn the_builders_fill_the_result_and_the_input() {
        assert_eq!(ActionInput::text("note", "Note").kind, InputKind::Text);
        assert_eq!(ActionInput::textarea("note", "Note").kind, InputKind::Textarea);
        assert_eq!(ActionInput::folder("folder", "Folder").kind, InputKind::Folder);
        let result = ActionResult::new()
            .message("done")
            .refresh()
            .download("/a.pdf")
            .redirect("/b")
            .entries(Vec::new());
        assert_eq!(result.message.as_deref(), Some("done"));
        assert!(result.refresh);
        assert_eq!(result.download_url.as_deref(), Some("/a.pdf"));
        assert_eq!(result.redirect_url.as_deref(), Some("/b"));
        assert_eq!(result.entries.len(), 0);
    }

    #[test]
    fn the_builders_register_their_handlers() {
        let plain = ServerAction::new("plain", "Plain").handle(|_| async { Ok(ActionResult::new()) });
        assert!(format!("{plain:?}").contains("handler: true"));
        let with_user =
            ServerAction::new("user", "User").handle_as::<TestUser, _, _>(|_, _| async { Ok(ActionResult::new()) });
        assert!(format!("{with_user:?}").contains("handler: true"));
        assert!(format!("{:?}", ServerAction::new("bare", "Bare")).contains("handler: false"));
    }
}
