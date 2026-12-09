//! Cabinet's console commands: `cabinet:variants`, `cabinet:refresh`, and `cabinet:clean`.

use laravel::console::{Console, command};
use laravel::db::col;

use crate::entry::{self, EntryTarget};
use crate::registry::registry;
use crate::tables::{ENTRIES, FILES, table};
use crate::{Kind, StoredFile};

/// Make the image variants that a transformer makes in the app, ahead of the first request.
#[command("cabinet:variants")]
pub async fn variants(
    /// Make only this variant, by name.
    #[arg(long)]
    variant: Option<String>,
    /// Make them again, also the ones that exist.
    #[arg(long)]
    fresh: bool,
    console: &mut Console,
) -> laravel::Result<()> {
    let registry = registry().await.map_err(crate::Error::into_laravel)?;
    let Some(transformer) = registry
        .transformer
        .clone()
        .filter(|transformer| transformer.makes_files())
    else {
        console.info("The transformer makes variants by URL; there is nothing to make in the app.");
        return Ok(());
    };
    let definitions: Vec<_> = match &variant {
        Some(name) => vec![registry.variant(name).map_err(crate::Error::into_laravel)?.clone()],
        None => registry.variants.clone(),
    };
    let ids: Vec<String> = table(FILES)
        .filter(col("kind").eq(Kind::Image.as_str()))
        .pluck("id")
        .await?;
    let mut made = 0;
    for id in ids {
        let Some(mut file) = StoredFile::find(&id).await.map_err(crate::Error::into_laravel)? else {
            continue;
        };
        if fresh {
            file.clear_variants().await.map_err(crate::Error::into_laravel)?;
        }
        for definition in &definitions {
            if crate::transform::ensure(&mut file, definition, &transformer)
                .await
                .map_err(crate::Error::into_laravel)?
                .is_some()
            {
                made += 1;
            }
        }
    }
    console.success(format!("{made} variants are ready."));
    Ok(())
}

/// Ask sources again about their items, and update the titles of placed models.
#[command("cabinet:refresh")]
pub async fn refresh(console: &mut Console) -> laravel::Result<()> {
    let registry = registry().await.map_err(crate::Error::into_laravel)?;
    let entries = entry::query(col("file_id").is_null())
        .await
        .map_err(crate::Error::into_laravel)?;
    let mut updated = 0;
    for entry in entries {
        let info = match &entry.target {
            EntryTarget::External(id) => match registry.source(&entry.source) {
                Ok(source) => serde_json::to_value(source.resolve(id).await?)?,
                Err(_) => continue,
            },
            EntryTarget::Record { kind, key } => {
                let Some(record) = registry.record_type(kind) else {
                    continue;
                };
                match (record.find)(key.clone()).await? {
                    Some(found) => serde_json::json!({ "title": found.title, "url": found.url }),
                    None => continue,
                }
            }
            EntryTarget::File(_) => continue,
        };
        let mut metadata = entry.metadata.clone();
        metadata["info"] = info;
        table(ENTRIES)
            .filter(col("id").eq(entry.id.as_str()))
            .update(laravel::db::values! { metadata: &metadata })
            .await?;
        updated += 1;
    }
    console.success(format!("{updated} entries are up to date."));
    Ok(())
}

/// Delete stored files that no entry has, such as after `CABINET_DELETE_ORPHANS=false`.
#[command("cabinet:clean")]
pub async fn clean(
    /// Only list what would be deleted.
    #[arg(long)]
    dry_run: bool,
    console: &mut Console,
) -> laravel::Result<()> {
    let used = table(ENTRIES).select(["file_id"]).filter(col("file_id").is_not_null());
    let orphans: Vec<String> = table(FILES).filter(col("id").is_not_in(used)).pluck("id").await?;
    for id in &orphans {
        let Some(file) = StoredFile::find(id).await.map_err(crate::Error::into_laravel)? else {
            continue;
        };
        if dry_run {
            console.line(format!("{} ({})", file.name, file.path));
        } else {
            file.delete().await.map_err(crate::Error::into_laravel)?;
        }
    }
    let verb = if dry_run { "would be deleted" } else { "deleted" };
    console.success(format!("{} files without entries {verb}.", orphans.len()));
    Ok(())
}
