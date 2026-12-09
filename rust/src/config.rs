use laravel::config::Section;

/// The `CABINET_*` settings. `CabinetServiceProvider` reads them from the environment. The PHP
/// package reads the same keys.
#[derive(Debug, Clone, Section)]
pub struct CabinetConfig {
    /// The disk that stores new files and their variants.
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
    /// The largest remote file that cabinet copies, in megabytes.
    #[env("CABINET_REMOTE_MAX_MEGABYTES", default = 100)]
    pub remote_max_megabytes: u64,
    /// How often `cabinet:sync` runs, in minutes. `0` turns the schedule off.
    #[env("CABINET_SYNC_MINUTES", default = 15)]
    pub sync_minutes: u64,
    /// Where a connected OAuth account goes back to.
    #[env("CABINET_CONNECTED_URL", default = "/")]
    pub connected_url: String,
    /// The URL of an imgproxy server. When it is set and no transformer is registered, cabinet
    /// uses imgproxy.
    #[env("CABINET_IMGPROXY_URL", default = "")]
    pub imgproxy_url: String,
    /// The imgproxy key, in hex. Without it, URLs are unsigned.
    #[env("CABINET_IMGPROXY_KEY", default = "")]
    pub imgproxy_key: String,
    /// The imgproxy salt, in hex.
    #[env("CABINET_IMGPROXY_SALT", default = "")]
    pub imgproxy_salt: String,
    /// The zone of Cloudflare Images, such as `https://example.com`. When it is set and no
    /// transformer is registered, cabinet uses Cloudflare.
    #[env("CABINET_CLOUDFLARE_ZONE", default = "")]
    pub cloudflare_zone: String,
    /// The client ID of the Microsoft Graph app.
    #[env("CABINET_GRAPH_CLIENT_ID", default = "")]
    pub graph_client_id: String,
    /// The client secret of the Microsoft Graph app.
    #[env("CABINET_GRAPH_CLIENT_SECRET", default = "")]
    pub graph_client_secret: String,
    /// The tenant of the Microsoft Graph app: `common`, a tenant ID, or a name.
    #[env("CABINET_GRAPH_TENANT", default = "common")]
    pub graph_tenant: String,
    /// The key of the Dropbox app.
    #[env("CABINET_DROPBOX_KEY", default = "")]
    pub dropbox_key: String,
    /// The secret of the Dropbox app.
    #[env("CABINET_DROPBOX_SECRET", default = "")]
    pub dropbox_secret: String,
    /// The client ID of the Google app.
    #[env("CABINET_GOOGLE_CLIENT_ID", default = "")]
    pub google_client_id: String,
    /// The client secret of the Google app.
    #[env("CABINET_GOOGLE_CLIENT_SECRET", default = "")]
    pub google_client_secret: String,
}

impl CabinetConfig {
    /// The current settings.
    pub fn current() -> Self {
        laravel::config().section::<Self>().clone()
    }
}
