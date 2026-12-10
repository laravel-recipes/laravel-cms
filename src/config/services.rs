use laravel::config::Section;

#[derive(Debug, Clone, Section)]
pub struct Sentry {
    #[env("SENTRY_DSN")]
    pub dsn: Option<String>,
}

/// The WordPress site being imported over its REST API. When all three are set,
/// `wp:import` reads the site over HTTP instead of from its database.
#[derive(Debug, Clone, Section)]
pub struct WordPress {
    /// The site's address, such as `https://example.com`.
    #[env("WORDPRESS_URL")]
    pub url: Option<String>,
    /// An administrator's username.
    #[env("WORDPRESS_USERNAME")]
    pub username: Option<String>,
    /// An Application Password for that administrator, from their profile in wp-admin.
    #[env("WORDPRESS_APP_PASSWORD")]
    pub app_password: Option<String>,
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
