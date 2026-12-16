use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("activity_log", |table| {
            table.id();
            table.string("log_name").index();
            table.text("description");
            table.string("event").nullable();
            table.string("subject_type").nullable();
            table.string("subject_id").nullable();
            table.string("causer_type").nullable();
            table.string("causer_id").nullable();
            table.json("properties");
            table.uuid("batch_uuid").nullable().index();
            table.timestamp("created_at").index();

            table.index(["subject_type", "subject_id"]);
            table.index(["causer_type", "causer_id"]);
        })
        .await
}
