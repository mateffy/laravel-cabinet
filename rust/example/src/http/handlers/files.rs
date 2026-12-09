use laravel::inertia::{self, Page, props};

pub async fn index() -> laravel::Result<Page> {
    Ok(inertia::render("Files", props! {}))
}
