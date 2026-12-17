use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("users", |table| {
            table.id();
            table.string("name");
            table.string("email").unique();
            table.string("password");
            table.remember_token();
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("posts", |table| {
            table.id();
            table.string("title");
            table.text("body").nullable();
            table.integer("views").default(0);
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("documents", |table| {
            table.uuid("id").primary();
            table.string("name");
        })
        .await?;

    tx.schema()
        .create("notes", |table| {
            table.id();
            table.string("title");
            table.soft_deletes();
            table.timestamps();
        })
        .await
}
