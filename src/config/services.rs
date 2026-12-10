use laravel::config::Section;

#[derive(Debug, Clone, Section)]
pub struct Sentry {
    #[env("SENTRY_DSN")]
    pub dsn: Option<String>,
}

/// Laravel Cloud's API, for purging edge-cached pages when they change. Without
/// both values, changed pages stay cached until their cache lifetime ends.
#[derive(Debug, Clone, Section)]
pub struct Cloud {
    #[env("CLOUD_API_TOKEN")]
    pub token: Option<String>,
    /// Such as `env-a36d3be1-…`.
    #[env("CLOUD_ENVIRONMENT_ID")]
    pub environment: Option<String>,
    #[env("CLOUD_API_URL", default = "https://cloud.laravel.com/api")]
    pub api_url: String,
}
