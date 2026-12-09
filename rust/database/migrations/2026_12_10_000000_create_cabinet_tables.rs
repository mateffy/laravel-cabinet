//! Cabinet's tables, as the shared specification (section 4) gives them. The PHP package has a
//! migration with the same name, so the app that migrates first makes the tables, and each table
//! is made only when it doesn't exist yet.

use laravel::db::schema::Blueprint;
use laravel::db::{AnyTransaction, values};

#[expect(clippy::too_many_lines, reason = "one list of the tables of the specification")]
pub(crate) async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    if !tx.schema().has_table("cabinet_meta").await? {
        tx.schema()
            .create("cabinet_meta", |table| {
                utf8mb4(table);
                table.string("key").length(64).primary();
                table.text("value");
            })
            .await?;
        laravel::db::table("cabinet_meta")
            .insert(values! { key: "schema_version", value: "2" })
            .await?;
    }

    if !tx.schema().has_table("cabinet_folders").await? {
        tx.schema()
            .create("cabinet_folders", |table| {
                utf8mb4(table);
                table.string("path").length(512).primary();
                table.string("parent").length(512).index();
                table.string("name").length(255);
                table.json("rules").nullable();
                table.big_integer("created_at");
                table.big_integer("updated_at");
            })
            .await?;
    }

    if !tx.schema().has_table("cabinet_entries").await? {
        tx.schema()
            .create("cabinet_entries", |table| {
                utf8mb4(table);
                table.string("id").length(26).primary();
                table.string("folder").length(512);
                table.string("name").length(255);
                table.string("kind").length(16);
                table.string("source").length(32);
                table.big_integer("position").default(0);
                table.string("disk").length(64).nullable();
                table.string("path").length(1024).nullable();
                table.string("mime").length(255).nullable();
                table.big_integer("size").nullable();
                table.string("checksum").length(64).nullable().index();
                table.json("variants").nullable();
                table.string("external_id").length(512).nullable();
                table.string("connection_id").length(26).nullable();
                table.string("version").length(255).nullable();
                table.string("sync_state").length(16).nullable();
                table.big_integer("synced_at").nullable();
                table.json("policy").nullable();
                table.string("record_type").length(64).nullable();
                table.string("record_key").length(191).nullable();
                table.json("metadata");
                table.big_integer("created_at");
                table.big_integer("updated_at");

                table.index(["folder", "position"]);
                table.index(["source", "external_id"]);
                table.unique(["connection_id", "external_id"]);
                table.index(["record_type", "record_key"]);
                table.index(["sync_state"]);
            })
            .await?;
    }

    if !tx.schema().has_table("cabinet_references").await? {
        tx.schema()
            .create("cabinet_references", |table| {
                utf8mb4(table);
                table.string("id").length(26).primary();
                table.string("entry_id").length(26).index();
                table.string("model_type").length(64);
                table.string("model_key").length(191);
                table.string("role").length(64);
                table.integer("position");
                table.big_integer("created_at");
                table.big_integer("updated_at");

                table.unique(["model_type", "model_key", "role", "entry_id"]);
                table.index(["model_type", "model_key", "role", "position"]);
                table
                    .foreign(["entry_id"])
                    .references("cabinet_entries", ["id"])
                    .cascade_on_delete();
            })
            .await?;
    }

    if !tx.schema().has_table("cabinet_connections").await? {
        tx.schema()
            .create("cabinet_connections", |table| {
                utf8mb4(table);
                table.string("id").length(26).primary();
                table.string("connector").length(32);
                table.string("name").length(255);
                table.string("mount").length(512).unique();
                table.string("owner_type").length(64).nullable();
                table.string("owner_key").length(191).nullable();
                table.json("config");
                table.text("credentials").nullable();
                table.json("rules").nullable();
                table.json("policy");
                table.string("state").length(16);
                table.text("error").nullable();
                table.text("cursor").nullable();
                table.big_integer("synced_at").nullable();
                table.big_integer("created_at");
                table.big_integer("updated_at");
            })
            .await?;
    }

    Ok(())
}

/// MySQL and MariaDB only; the other databases ignore both. A binary collation, because paths and
/// external IDs are case-sensitive: `Images` and `images` are two folders.
fn utf8mb4(table: &mut Blueprint) {
    table.charset("utf8mb4");
    table.collation("utf8mb4_bin");
}
