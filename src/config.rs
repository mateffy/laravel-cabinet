use laravel::config::Section;

/// The `CABINET_*` settings. `CabinetServiceProvider` reads them from the environment.
#[derive(Debug, Clone, Section)]
pub struct CabinetConfig {
    /// The disk that stores uploaded files and generated variants.
    #[env("CABINET_DISK", default = "local")]
    pub disk: String,
    /// The directory on the disk that holds cabinet's files.
    #[env("CABINET_DIRECTORY", default = "cabinet")]
    pub directory: String,
    /// The database connection of cabinet's tables. Empty means the default connection, which is
    /// the tenant's database inside a tenant scope.
    #[env("CABINET_CONNECTION", default = "")]
    pub connection: String,
    /// Whether to register the HTTP API that the React components use.
    #[env("CABINET_ROUTES", default = true)]
    pub routes: bool,
    /// The path the HTTP API starts with.
    #[env("CABINET_PREFIX", default = "/cabinet")]
    pub prefix: String,
    /// The largest upload the HTTP API accepts, in megabytes. A folder's rules can lower it.
    #[env("CABINET_MAX_UPLOAD_MEGABYTES", default = 100)]
    pub max_upload_megabytes: u64,
    /// How long a temporary URL to a file works, in minutes.
    #[env("CABINET_URL_MINUTES", default = 60)]
    pub url_minutes: u64,
    /// Whether a stored file is deleted with its last entry.
    #[env("CABINET_DELETE_ORPHANS", default = true)]
    pub delete_orphans: bool,
}

impl CabinetConfig {
    /// The current settings.
    pub fn current() -> Self {
        laravel::config().section::<Self>().clone()
    }
}
