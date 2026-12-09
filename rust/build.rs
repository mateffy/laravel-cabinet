//! Rebuilds when a migration changes: `migrations!` embeds them.

fn main() {
    println!("cargo::rerun-if-changed=database/migrations");
}
