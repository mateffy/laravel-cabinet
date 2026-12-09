//! Cabinet's console commands: `cabinet:variants`, `cabinet:refresh`, `cabinet:sync`, and
//! `cabinet:clean`.

use laravel::console::{Console, command};
use laravel::container::Registrar;
use laravel::db::col;

use crate::entry;
use crate::registry::registry;
use crate::{CabinetConfig, Error, Kind};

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
    let registry = registry().await.map_err(Error::into_laravel)?;
    let Some(transformer) = registry
        .transformer
        .clone()
        .filter(|transformer| transformer.makes_files())
    else {
        console.info("The transformer makes variants by URL; there is nothing to make in the app.");
        return Ok(());
    };
    let definitions: Vec<_> = match &variant {
        Some(name) => vec![registry.variant(name).map_err(Error::into_laravel)?.clone()],
        None => registry.variants.clone(),
    };
    let images = entry::query(col("kind").eq(Kind::Image.as_str()) & col("path").is_not_null())
        .await
        .map_err(Error::into_laravel)?;
    let mut made = 0;
    for mut image in images {
        if fresh {
            image.clear_variants().await.map_err(Error::into_laravel)?;
        }
        for definition in &definitions {
            if crate::transform::ensure(&registry, &mut image, definition, &transformer)
                .await
                .map_err(Error::into_laravel)?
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
    let entries = entry::query(col("path").is_null() & col("connection_id").is_null())
        .await
        .map_err(Error::into_laravel)?;
    let mut updated = 0;
    for mut entry in entries {
        if entry.refresh().await.map_err(Error::into_laravel)? {
            updated += 1;
        }
    }
    console.success(format!("{updated} entries are up to date."));
    Ok(())
}

/// Sync the connections: their changes since the cursor, and the copies that wait. Runs every
/// `CABINET_SYNC_MINUTES` minutes.
#[command("cabinet:sync")]
pub async fn sync(console: &mut Console) -> laravel::Result<()> {
    let summary = crate::sync::all().await.map_err(Error::into_laravel)?;
    console.success(format!(
        "{} connections synced: {} updated, {} missing, {} detached, {} deleted, {} copied, {} failed.",
        summary.connections,
        summary.updated,
        summary.missing,
        summary.detached,
        summary.deleted,
        summary.copied,
        summary.failed
    ));
    Ok(())
}

/// Schedules `cabinet:sync` every `CABINET_SYNC_MINUTES` minutes. `0` keeps the schedule off.
pub(crate) fn schedule(app: &mut Registrar, config: &CabinetConfig) {
    if config.sync_minutes == 0 {
        return;
    }
    app.schedule()
        .command("cabinet:sync")
        .cron(format!("*/{} * * * *", config.sync_minutes));
}

/// Remove the references of models that no longer exist.
#[command("cabinet:clean")]
pub async fn clean(
    /// Only list what would be removed.
    #[arg(long)]
    dry_run: bool,
    console: &mut Console,
) -> laravel::Result<()> {
    let gone = crate::references::clean(dry_run).await.map_err(Error::into_laravel)?;
    for (model_type, model_key) in &gone {
        console.line(format!("{model_type} {model_key}"));
    }
    let verb = if dry_run { "would lose" } else { "lost" };
    console.success(format!(
        "{} models that no longer exist {verb} their references.",
        gone.len()
    ));
    Ok(())
}
