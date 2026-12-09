use std::fmt;
use std::future::Future;
use std::marker::PhantomData;

use futures::future::BoxFuture;
use laravel::auth::Authenticatable;
use laravel::http::Request;
use serde::Serialize;

use crate::registry::registry;
use crate::{Entry, Error, FolderPath, Kind};

/// What a request to the HTTP API wants to do.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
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
    /// List, add, change, or remove connections.
    Manage,
    /// Run the server action with this name, such as `send-to-client`.
    Run(String),
}

/// What an action is done to: a folder, and the entry or the connection when there is one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    /// The folder: the one listed or added to, the one that holds the entry, or the mount of the
    /// connection.
    pub folder: FolderPath,
    /// The entry, for actions on one.
    pub entry: Option<TargetEntry>,
    /// The connection's ID, for actions on one.
    pub connection: Option<String>,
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

/// Asks the app's authorizer whether `request` may do `action` to `folder`, or to `entry` in it.
/// A refusal, or no authorizer, is a 403. Use it in handlers of your own, such as one that
/// attaches entries that a user picked.
pub async fn authorize_request(
    request: &Request,
    action: Action,
    folder: &FolderPath,
    entry: Option<&Entry>,
) -> laravel::Result<()> {
    allow(request, action, folder, entry).await
}

pub(crate) async fn allow(
    request: &Request,
    action: Action,
    folder: &FolderPath,
    entry: Option<&Entry>,
) -> laravel::Result<()> {
    let target = Target {
        folder: folder.clone(),
        entry: entry.map(|entry| TargetEntry {
            id: entry.id.clone(),
            kind: entry.kind,
            source: entry.source.clone(),
        }),
        connection: entry.and_then(|entry| entry.remote.as_ref().map(|remote| remote.connection_id.clone())),
    };
    decide(request, action, target).await
}

/// As [`allow`], with a connection as the target: its mount and its ID go to the authorizer.
pub(crate) async fn allow_connection(
    request: &Request,
    action: Action,
    connection: &crate::Connection,
) -> laravel::Result<()> {
    decide(
        request,
        action,
        Target {
            folder: connection.mount.clone(),
            entry: None,
            connection: Some(connection.id.clone()),
        },
    )
    .await
}

async fn decide(request: &Request, action: Action, target: Target) -> laravel::Result<()> {
    let registry = registry().await.map_err(Error::into_laravel)?;
    let Some(authorizer) = registry.authorizer.as_ref() else {
        return Err(Error::Forbidden.into_laravel());
    };
    if authorizer.authorize(request, action, target).await? {
        Ok(())
    } else {
        Err(Error::Forbidden.into_laravel())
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
    fn an_authorizer_can_be_built_from_a_closure() {
        let authorizer = authorize_with(|_: Option<TestUser>, action, target| async move {
            Ok(action == Action::View && target.folder.is_root())
        });
        assert_eq!(format!("{:?}", &authorizer as &dyn Authorizer), "Authorizer");
        assert_eq!(format!("{:?}", &AllowAll as &dyn Authorizer), "Authorizer");
    }
}
