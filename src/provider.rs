use std::sync::Arc;

use laravel::auth::Authenticatable;
use laravel::config::{Config, Env};
use laravel::container::{Container, Registrar};
use laravel::foundation::ServiceProvider;
use laravel::model::Model;

use crate::causer::RecordCauser;
use crate::draft::{ActivityDraft, Hooks};
use crate::models::{self, LogOptions};

// The same migration for each framework version, which differ in the type a migration takes.
#[cfg(not(feature = "laravel-rust-0-2"))]
laravel::db::migrations!(fn migrations = "database/migrations");
#[cfg(feature = "laravel-rust-0-2")]
laravel::db::migrations!(fn migrations = "database/migrations-0.2");

type Registration = Arc<dyn Fn(&mut Registrar) + Send + Sync>;

/// Registers the activity log: its table, the `activitylog:clean` command, and logging for the
/// models and causer you choose.
///
/// ```ignore
/// providers.add(
///     ActivityLogServiceProvider::new()
///         .log::<Todo>()
///         .log_with::<Post>(LogOptions::new().in_log("posts").except(["body"]))
///         .causer::<User>(),
/// );
/// ```
#[derive(Default)]
pub struct ActivityLogServiceProvider {
    registrations: Vec<Registration>,
    hooks: Hooks,
    problems: Vec<String>,
}

impl ActivityLogServiceProvider {
    pub fn new() -> Self {
        Self::default()
    }

    /// Log `M`'s creates, updates, and deletes.
    pub fn log<M: Model + Send + Sync + 'static>(self) -> Self {
        self.log_with(LogOptions::<M>::new())
    }

    /// Log `M`'s creates, updates, and deletes with `options`.
    pub fn log_with<M: Model + Send + Sync + 'static>(mut self, options: LogOptions<M>) -> Self {
        for column in options.unknown_columns() {
            self.problems.push(format!(
                "{} has no column `{column}` to log or leave out.",
                M::META.name
            ));
        }

        self.registrations
            .push(Arc::new(move |app| models::listen::<M>(app, options.clone())));
        self
    }

    /// Changes every activity just before it is saved, such as to add the request's IP
    /// address. Hooks run in the order they're added, after a model's and an activity's own
    /// `tap`, and before placeholders in the description are filled in.
    pub fn before_logging(mut self, hook: impl Fn(&mut ActivityDraft) + Send + Sync + 'static) -> Self {
        self.hooks.0.push(Arc::new(hook));
        self
    }

    /// Record the logged-in `U` as the causer of the activities each request logs.
    pub fn causer<U: Authenticatable + Model>(mut self) -> Self {
        self.registrations.push(Arc::new(|app| {
            app.middleware()
                .web(|web| {
                    web.append(RecordCauser::<U>::new());
                })
                .api(|api| {
                    api.append(RecordCauser::<U>::new());
                });
        }));
        self
    }
}

impl ServiceProvider for ActivityLogServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }

    fn register(&self, app: &mut Registrar) {
        app.migrations().add(migrations());
        app.discover(env!("CARGO_CRATE_NAME"));
        app.instance(self.hooks.clone());

        for registration in &self.registrations {
            registration(app);
        }
    }

    async fn boot(&self, _app: &Container) -> laravel::Result<()> {
        match self.problems.as_slice() {
            [] => Ok(()),
            problems => Err(laravel::Error::msg(format!("Activity log: {}", problems.join(" ")))),
        }
    }
}
