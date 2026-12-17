#![allow(dead_code, reason = "each test file uses a different part of these helpers")]

use laravel::auth::{Authenticatable, RememberToken};
use laravel::foundation::ApplicationBuilder;
use laravel::hash::PasswordHash;
use laravel::model::{self, create, model};
use laravel::str::Uuid;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use laravel_rust_activity_log::ActivityLogServiceProvider;

#[cfg(not(feature = "laravel-rust-0-2"))]
laravel::db::migrations!(fn migrations = "tests/migrations");
#[cfg(feature = "laravel-rust-0-2")]
laravel::db::migrations!(fn migrations = "tests/migrations-0.2");

#[model]
#[derive(Authenticatable)]
pub struct User {
    pub id: i64,
    pub name: String,
    pub email: String,
    #[serde(skip)]
    pub password: PasswordHash,
    #[serde(skip)]
    pub remember_token: Option<RememberToken>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct Post {
    pub id: i64,
    pub title: String,
    pub body: Option<String>,
    #[default]
    pub views: i64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// A model with a UUID key and no timestamps.
#[model]
pub struct Document {
    pub id: Uuid,
    pub name: String,
}

/// A model that is soft deleted by setting `deleted_at`.
#[model]
pub struct Note {
    pub id: i64,
    pub title: String,
    pub deleted_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// A test application that logs `Post` and `Document` and records the logged-in `User`.
pub fn configure() -> ApplicationBuilder {
    configure_with(
        ActivityLogServiceProvider::new()
            .log::<Post>()
            .log::<Document>()
            .causer::<User>(),
    )
}

/// The tests run on an in-memory SQLite database, or on the database in `TEST_DATABASE_URL`,
/// such as `postgres://postgres@127.0.0.1/activity_log_test`, which CI also tests against.
pub fn configure_with(provider: ActivityLogServiceProvider) -> ApplicationBuilder {
    let database_url = std::env::var("TEST_DATABASE_URL").unwrap_or_else(|_| "sqlite::memory:".to_owned());

    configure_on(&database_url, provider).refresh_database()
}

/// A test application on `database_url`, whose tables the test creates itself.
pub fn configure_on(database_url: &str, provider: ActivityLogServiceProvider) -> ApplicationBuilder {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_env("DATABASE_URL", database_url)
        .with_envs([
            ("SESSION_DRIVER", "memory"),
            ("CACHE_STORE", "memory"),
            ("BCRYPT_ROUNDS", "4"),
        ])
        .with_migrations(migrations())
        .with_auth(|auth, _| {
            auth.session::<model::Users<User>>();
        })
        .with_providers(move |providers| {
            providers.add(provider);
        })
        .with_routing(|routing, _| {
            routing
                .web(|route| {
                    route.post("/posts", async || {
                        post("From the web").await.map(|post| post.id.to_string())
                    });
                })
                .api(|route| {
                    route.post("/posts", async || {
                        post("From the API").await.map(|post| post.id.to_string())
                    });
                });
        })
}

pub fn create() -> Application {
    configure().create()
}

pub async fn user(name: &str) -> laravel::Result<User> {
    create!(User {
        name,
        email: format!("{}@example.com", name.to_lowercase()),
        password: "password",
    })
    .await
}

pub async fn post(title: &str) -> laravel::Result<Post> {
    create!(Post { title }).await
}

pub async fn note(title: &str) -> laravel::Result<Note> {
    create!(Note { title }).await
}

/// A test application logging only `Post`, with `options`, and recording the logged-in `User`.
pub fn create_logging_posts_with(options: laravel_rust_activity_log::LogOptions<Post>) -> Application {
    configure_with(ActivityLogServiceProvider::new().log_with(options).causer::<User>()).create()
}
