use std::future::Future;

/// A model that can be placed in folders, like a file: a contract next to its PDF, or a project
/// in a client's folder. Register the type with
/// [`CabinetServiceProvider::record`](crate::CabinetServiceProvider::record).
///
/// ```ignore
/// impl cabinet::Placeable for Contract {
///     const TYPE: &'static str = "contract";
///
///     fn record_key(&self) -> String { self.id.to_string() }
///     fn record_title(&self) -> String { self.title.clone() }
///     fn record_url(&self) -> Option<String> { route!(contracts::show, self.id).ok() }
///
///     async fn find_record(key: &str) -> laravel::Result<Option<Self>> {
///         Ok(Contract::find(key.parse::<i64>()?).await?)
///     }
/// }
/// ```
///
/// The entry stores the title and URL from when it was added; `cabinet:refresh` updates them.
pub trait Placeable: Sized + Send + Sync + 'static {
    /// The record type, in the database and in JSON, such as `contract`.
    const TYPE: &'static str;

    /// The model's key.
    fn record_key(&self) -> String;

    /// The name the entry shows.
    fn record_title(&self) -> String;

    /// The page to open for the model.
    fn record_url(&self) -> Option<String> {
        None
    }

    /// The model with this key.
    fn find_record(key: &str) -> impl Future<Output = laravel::Result<Option<Self>>> + Send;
}
