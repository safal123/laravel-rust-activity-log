use std::marker::PhantomData;

use laravel::auth::Authenticatable;
use laravel::http::{Middleware, Next, Request, Response};
use laravel::model::Model;

use crate::scope;

/// Makes the logged-in `U` the causer of every activity the request logs.
///
/// [`ActivityLogServiceProvider::causer`](crate::ActivityLogServiceProvider::causer) adds it to
/// the `web` and `api` groups, after the session and authentication have run.
pub struct RecordCauser<U>(PhantomData<fn() -> U>);

impl<U> RecordCauser<U> {
    pub fn new() -> Self {
        Self(PhantomData)
    }
}

impl<U> Default for RecordCauser<U> {
    fn default() -> Self {
        Self::new()
    }
}

impl<U: Authenticatable + Model> Middleware for RecordCauser<U> {
    async fn handle(&self, request: Request, next: Next) -> laravel::Result<Response> {
        // A failure to find the user is the request's own business: its handler sees the same
        // error. The activity log only goes without a causer.
        match request.user::<U>().await {
            Ok(Some(user)) => Ok(scope::acting(&user, next.run(request)).await),
            Ok(None) => Ok(next.run(request).await),
            Err(error) => {
                tracing::debug!(%error, "activity log couldn't find the logged-in user");
                Ok(next.run(request).await)
            }
        }
    }
}
