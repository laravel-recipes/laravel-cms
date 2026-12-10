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
