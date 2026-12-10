use laravel::config::Section;

#[derive(Debug, Clone, Section)]
pub struct Sentry {
    #[env("SENTRY_DSN")]
    pub dsn: Option<String>,
}

/// The WordPress site the CMS is taking over, while it's still live.
#[derive(Debug, Clone, Section)]
pub struct WordPress {
    /// Where WordPress answers, such as `http://127.0.0.1:8000`. When set, the CMS
    /// sends WordPress every request it can't answer fully itself.
    #[env("WORDPRESS_URL")]
    pub url: Option<String>,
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
