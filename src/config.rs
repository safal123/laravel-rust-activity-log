use laravel::config::Section;

#[derive(Debug, Clone, Section)]
pub struct ActivityLogConfig {
    /// Turn the activity log on or off. When it is off, nothing is written.
    #[env("ACTIVITY_LOG_ENABLED", default = true)]
    pub enabled: bool,

    /// The log an activity goes into when no other log is named.
    #[env("ACTIVITY_LOG_DEFAULT_LOG_NAME", default = "default")]
    pub default_log_name: String,

    /// More columns that are never logged, for any model, on top of `password` and
    /// `remember_token`, which never are.
    #[env("ACTIVITY_LOG_HIDDEN", separator = ",")]
    pub hidden: Vec<String>,

    /// How many days `activitylog:clean` keeps activities for.
    #[env("ACTIVITY_LOG_KEEP_DAYS", default = 365)]
    pub keep_days: u32,
}

/// Columns no model logs: secrets every app has.
const ALWAYS_HIDDEN: [&str; 2] = ["password", "remember_token"];

/// Every column that is never logged or shown: `password`, `remember_token`, and the app's
/// `ACTIVITY_LOG_HIDDEN`.
pub(crate) fn hidden_columns() -> Vec<String> {
    let config = laravel::config();
    let extra = &config.section::<ActivityLogConfig>().hidden;

    ALWAYS_HIDDEN
        .iter()
        .map(|&column| column.to_owned())
        .chain(extra.iter().cloned())
        .collect()
}
