use cabinet::sources::{Link, Scheme, Vimeo, YouTube};
use cabinet::transform::Native;
use cabinet::{AllowAll, CabinetServiceProvider, Kind};
use laravel::foundation::ApplicationBuilder;
use laravel::{Application, inertia, model};

use crate::http::middleware::{HandleInertiaRequests, example_middleware};
use crate::models::{Contact, SharedFolder, User, Variant};
use crate::routes;

laravel::db::migrations!(fn migrations = "database/migrations");

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_migrations(migrations())
        .with_schema(laravel::db::schema!("database/schema"))
        // In the browser, it trusts the service worker's forwarded headers and lets the page frame
        // the app. On a server, it changes nothing.
        .with_providers(|providers| {
            providers.add(laravel_rust_wasm::WasmServiceProvider);
            providers.add(
                CabinetServiceProvider::new()
                    .variants::<Variant>()
                    .model::<Contact>()
                    .fixed::<SharedFolder>("shared")
                    .source(YouTube)
                    .source(Vimeo)
                    .source(Link::new().scheme(Scheme::new("spotify").kind(Kind::Audio).open(spotify_page)))
                    .transformer(Native::new())
                    // Each visitor runs their own copy of the demo, so everyone may do everything.
                    // A real app checks the user here, with `cabinet::authorize_with`.
                    .authorize(AllowAll),
            );
        })
        .with_auth(|auth, _| {
            auth.session::<model::Users<User>>();
        })
        .with_routing(|routing, _| {
            routing
                .web(routes::web::routes)
                .api(routes::api::routes)
                .channels(routes::channels::routes)
                .health("/up");
        })
        .with_middleware(|middleware, _| {
            middleware.web(|web| {
                web.append(inertia::middleware(HandleInertiaRequests))
                    .append(example_middleware);
            });
        })
}

pub fn create() -> Application {
    configure().create()
}

/// `spotify:track:{id}` opens the track's page when the Spotify app isn't installed.
fn spotify_page(uri: &str) -> Option<String> {
    let mut parts = uri.strip_prefix("spotify:")?.split(':');
    let (kind, id) = (parts.next()?, parts.next()?);
    Some(format!("https://open.spotify.com/{kind}/{id}"))
}
