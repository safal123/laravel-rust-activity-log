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
