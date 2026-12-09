use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("contacts", |table| {
            table.id();
            table.string("name");
            table.string("email");
            table.string("city");
            table.string("color").length(7);
            table.timestamps();
        })
        .await
}
