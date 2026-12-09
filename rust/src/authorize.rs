use std::fmt;
use std::future::Future;
use std::marker::PhantomData;

use futures::future::BoxFuture;
use laravel::auth::Authenticatable;
use laravel::http::Request;
use serde::Serialize;

use crate::{FolderPath, Kind};

/// What a request to the HTTP API wants to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    /// List a folder, or show, download, or preview an entry.
    View,
    /// Add an entry or a folder to a folder.
    Create,
    /// Rename, move, or reorder an entry or a folder.
    Update,
    /// Delete an entry or a folder.
    Delete,
}

/// What an action is done to: a folder, or an entry in a folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    /// The folder: the one listed or added to, or the one that holds the entry.
    pub folder: FolderPath,
    /// The entry, for actions on one.
    pub entry: Option<TargetEntry>,
}

/// The entry an action is done to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetEntry {
    /// Its ID.
    pub id: String,
    /// Its kind.
    pub kind: Kind,
    /// Its source, such as `disk` or `youtube`.
    pub source: String,
}

/// Decides which requests the HTTP API serves. The app must register one with
/// [`CabinetServiceProvider::authorize`](crate::CabinetServiceProvider::authorize) when the API
/// is on: without one, the app doesn't start.
///
/// Most apps use [`authorize_with`], which gives a closure the logged-in user.
pub trait Authorizer: Send + Sync + 'static {
    /// Whether `request` may do `action` to `target`.
    fn authorize<'a>(
        &'a self,
        request: &'a Request,
        action: Action,
        target: Target,
    ) -> BoxFuture<'a, laravel::Result<bool>>;
}

/// An authorizer from a closure that gets the logged-in user of type `U`, or `None` for a guest.
///
/// ```ignore
/// .authorize(cabinet::authorize_with(|user: Option<User>, action, target| async move {
///     let Some(user) = user else { return Ok(false) };
///     Ok(match target.folder.segments().next() {
///         Some("contacts") => user.can_see_contacts(),
///         _ => action == Action::View,
///     })
/// }))
/// ```
pub fn authorize_with<U, F, Fut>(check: F) -> impl Authorizer
where
    U: Authenticatable,
    F: Fn(Option<U>, Action, Target) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = laravel::Result<bool>> + Send + 'static,
{
    Closure {
        check,
        user: PhantomData::<fn() -> U>,
    }
}

struct Closure<U, F> {
    check: F,
    user: PhantomData<fn() -> U>,
}

impl<U, F, Fut> Authorizer for Closure<U, F>
where
    U: Authenticatable,
    F: Fn(Option<U>, Action, Target) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = laravel::Result<bool>> + Send + 'static,
{
    fn authorize<'a>(
        &'a self,
        request: &'a Request,
        action: Action,
        target: Target,
    ) -> BoxFuture<'a, laravel::Result<bool>> {
        Box::pin(async move {
            let user = request.user::<U>().await?;
            (self.check)(user, action, target).await
        })
    }
}

/// Allows every request, also from guests. For demos and for apps that guard the API's routes with
/// middleware of their own.
#[derive(Debug, Clone, Copy, Default)]
pub struct AllowAll;

impl Authorizer for AllowAll {
    fn authorize<'a>(&'a self, _: &'a Request, _: Action, _: Target) -> BoxFuture<'a, laravel::Result<bool>> {
        Box::pin(async { Ok(true) })
    }
}

impl fmt::Debug for dyn Authorizer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Authorizer")
    }
}
