//! Values that apply to every activity logged while some code runs: who is acting, which batch
//! the activities belong to, and whether logging is paused.
//!
//! They live in the request's (or command's, or job's) context as hidden values, so they never
//! show up in log lines, and a queued job starts with the values of the code that dispatched it.

use laravel::context::{self, Context};
use laravel::model::Model;
use laravel::str::Uuid;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::values::{attributes, key_of};

const CAUSER: &str = "activity_log.causer";
const BATCH: &str = "activity_log.batch";
const PAUSED: &str = "activity_log.paused";

tokio::task_local! {
    /// The current causer's columns, for `:causer.*` placeholders. They stay in memory for the
    /// work they belong to instead of in the context, so they never travel into a queued job.
    static CAUSER_COLUMNS: (Causer, Map<String, Value>);
}

/// The model that caused an activity: its morph type and key.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Causer {
    pub causer_type: String,
    pub causer_id: String,
}

impl Causer {
    pub fn of<M: Model>(model: &M) -> Self {
        Self {
            causer_type: M::META.morph.to_owned(),
            causer_id: key_of(model),
        }
    }
}

/// Runs `work` with `causer` as the causer of every activity it logs, such as in a console
/// command or a job, where no one is logged in. The previous causer comes back afterwards.
pub async fn caused_by<M: Model, T>(causer: &M, work: impl Future<Output = T>) -> T {
    let columns = (Causer::of(causer), attributes(causer, |_| true));

    with_value(CAUSER, Some(Causer::of(causer)), CAUSER_COLUMNS.scope(columns, work)).await
}

/// Runs `work` with every activity it logs in one batch, so they can be found together with
/// [`Activity::in_batch`](crate::Activity::in_batch). A batch inside a batch joins the outer one.
pub async fn batch<T>(work: impl Future<Output = T>) -> T {
    if current_batch().is_some() {
        return work.await;
    }

    with_value(BATCH, Some(laravel::str::uuid7()), work).await
}

/// Runs `work` without logging any activity, such as in a seeder or an import.
pub async fn without_logging<T>(work: impl Future<Output = T>) -> T {
    with_value(PAUSED, Some(true), work).await
}

pub(crate) fn set_causer(causer: &Causer) {
    if Context::current().is_some() {
        context::add_hidden(CAUSER, causer);
    }
}

/// Runs `work`, a request, with `user` as its causer.
pub(crate) async fn acting<M: Model, T>(user: &M, work: impl Future<Output = T>) -> T {
    let causer = Causer::of(user);
    set_causer(&causer);

    CAUSER_COLUMNS.scope((causer, attributes(user, |_| true)), work).await
}

/// The columns of `causer`, when it is the one the current work runs as.
pub(crate) fn causer_columns(causer: &Causer) -> Option<Map<String, Value>> {
    CAUSER_COLUMNS
        .try_with(|(current, columns)| (current == causer).then(|| columns.clone()))
        .ok()
        .flatten()
}

pub(crate) fn current_causer() -> Option<Causer> {
    read(CAUSER)
}

pub(crate) fn current_batch() -> Option<Uuid> {
    read(BATCH)
}

pub(crate) fn is_paused() -> bool {
    read::<bool>(PAUSED).unwrap_or(false)
}

fn read<T: serde::de::DeserializeOwned>(key: &str) -> Option<T> {
    Context::current()?;

    context::get_hidden(key)
}

async fn with_value<V, T>(key: &str, value: Option<V>, work: impl Future<Output = T>) -> T
where
    V: Serialize + serde::de::DeserializeOwned,
{
    if Context::current().is_none() {
        return work.await;
    }

    let previous: Option<serde_json::Value> = context::get_hidden(key);
    put(key, value.as_ref());

    let output = work.await;

    put(key, previous.as_ref());

    output
}

fn put(key: &str, value: Option<&impl Serialize>) {
    match value {
        Some(value) => context::add_hidden(key, value),
        None => context::forget_hidden(key),
    }
}
