use laravel::config::database::{ConnectionConfig, Database};
use laravel::config::{self, Env};

#[config::section]
fn database(env: &Env) -> Database {
    let mut database = Database::from_env(env);

    // The WordPress site being imported. The importer only reads from it.
    database.add_connection(
        "wordpress",
        ConnectionConfig::new(env.get::<String>("WORDPRESS_DATABASE_URL").unwrap_or_default()),
    );

    database
}
