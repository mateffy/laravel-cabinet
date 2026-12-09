use laravel::db::AnyTransaction;

pub(crate) async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("cabinet_files", |table| {
            table.string("id").length(26).primary();
            table.string("disk").length(64);
            table.string("path").length(1024);
            table.string("name");
            table.string("mime").length(255);
            table.big_integer("size");
            table.string("checksum").length(64).index();
            table.string("kind").length(16).index();
            table.json("metadata");
            table.json("variants");
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("cabinet_entries", |table| {
            table.string("id").length(26).primary();
            table.string("folder").length(512);
            table.string("name");
            table.string("kind").length(16);
            table.string("source").length(32);
            table.string("file_id").length(26).nullable().index();
            table.string("external_id").length(512).nullable();
            table.string("record_type").length(64).nullable();
            table.string("record_key").length(191).nullable();
            table.json("metadata");
            table.big_integer("position").default(0);
            table.timestamps();

            table.index(["folder", "position"]);
            table.index(["source", "external_id"]);
            table.index(["record_type", "record_key"]);
            table.foreign(["file_id"]).references("cabinet_files", ["id"]);
        })
        .await?;

    tx.schema()
        .create("cabinet_folders", |table| {
            table.string("path").length(512).primary();
            table.string("parent").length(512).index();
            table.string("name");
            table.json("rules").nullable();
            table.timestamp("created_at");
        })
        .await?;

    Ok(())
}
