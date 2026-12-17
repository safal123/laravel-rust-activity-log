//! An activity log for Laravel for Rust applications.
//!
//! Register [`ActivityLogServiceProvider`] in `src/app.rs`, choose the models to log, and every
//! create, update, and delete of them is recorded with who did it. Log anything else with
//! [`activity`], and read the log back with the query helpers on [`Activity`].

mod activity;
mod causer;
mod clean;
mod config;
mod draft;
mod models;
mod pending;
mod placeholders;
mod provider;
mod query;
mod scope;
mod values;

pub use activity::{Activity, AttributeChange};
pub use causer::RecordCauser;
pub use config::ActivityLogConfig;
pub use draft::ActivityDraft;
pub use models::{LogOptions, ModelEvent};
pub use pending::{PendingActivity, activity};
pub use provider::ActivityLogServiceProvider;
pub use query::{ActivityQuery, HasActivity};
pub use scope::{Causer, batch, caused_by, without_logging};
