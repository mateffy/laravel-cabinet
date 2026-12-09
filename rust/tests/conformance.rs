//! The tables that the migration makes, against `spec/conformance/schema.json`: the logical
//! tables of the specification, and what each database reports.
//!
//! Set `CABINET_WRITE_CONFORMANCE=1` to write this database's section of the file instead, after
//! a deliberate change to the migration.

mod common;

use std::path::PathBuf;

use laravel::db::{self, Driver};
use laravel::testing::prelude::*;
use serde_json::{Map, Value, json};

const TABLES: [&str; 5] = [
    cabinet::tables::META,
    cabinet::tables::FOLDERS,
    cabinet::tables::ENTRIES,
    cabinet::tables::REFERENCES,
    cabinet::tables::CONNECTIONS,
];

fn snake_case(name: &str) -> String {
    let mut out = String::new();
    for (index, c) in name.chars().enumerate() {
        if c.is_uppercase() && index > 0 {
            out.push('_');
        }
        out.extend(c.to_lowercase());
    }
    out
}

async fn reported(table: &str) -> laravel::Result<Value> {
    let connection = db::default_connection()?;
    let columns: Vec<Value> = connection
        .schema()
        .columns(table)
        .await?
        .into_iter()
        .map(|column| {
            json!({
                "name": column.name,
                "type": column.type_name,
                "nullable": column.nullable,
                "default": column.default,
            })
        })
        .collect();
    let mut indexes: Vec<Value> = connection
        .schema()
        .indexes(table)
        .await?
        .into_iter()
        .map(|index| {
            json!({
                "name": if index.primary { "primary".to_owned() } else { index.name },
                "columns": index.columns,
                "unique": index.unique,
                "primary": index.primary,
            })
        })
        .collect();
    indexes.sort_by_key(|index| index["name"].as_str().unwrap_or_default().to_owned());
    let foreign_keys: Vec<Value> = connection
        .schema()
        .foreign_keys(table)
        .await?
        .into_iter()
        .map(|key| {
            json!({
                "columns": key.columns,
                "table": key.foreign_table,
                "foreign_columns": key.foreign_columns,
                "on_delete": snake_case(&format!("{:?}", key.on_delete)),
            })
        })
        .collect();
    Ok(json!({ "columns": columns, "indexes": indexes, "foreign_keys": foreign_keys }))
}

/// Checks the database's tables against the logical tables of the specification.
fn check_logical(logical: &Value, actual: &Value) {
    for (table, expected) in logical.as_object().unwrap() {
        let columns = actual[table]["columns"].as_array().unwrap();
        let names: Vec<&str> = columns.iter().map(|column| column["name"].as_str().unwrap()).collect();
        let expected_names: Vec<&str> = expected["columns"]
            .as_array()
            .unwrap()
            .iter()
            .map(|column| column["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, expected_names, "the columns of {table}");
        for column in expected["columns"].as_array().unwrap() {
            let found = columns.iter().find(|found| found["name"] == column["name"]).unwrap();
            assert_eq!(found["nullable"], column["nullable"], "{table}.{}", column["name"]);
        }
        for index in expected["indexes"].as_array().unwrap() {
            let found = actual[table]["indexes"]
                .as_array()
                .unwrap()
                .iter()
                .find(|found| found["columns"] == index["columns"] && found["primary"] == index["primary"]);
            let found = found.unwrap_or_else(|| panic!("{table} has no index {index}"));
            assert_eq!(found["unique"], index["unique"], "{table}: {index}");
            if index["primary"] == false {
                assert_eq!(found["name"], index["name"], "{table}: {index}");
            }
        }
    }
}

#[laravel::test(app = common::create)]
async fn the_tables_match_the_specification(_app: Application) -> laravel::Result<()> {
    let driver = match db::default_connection()?.driver() {
        Driver::Postgres => "postgres",
        Driver::MySql => "mysql",
        Driver::MariaDb => "mariadb",
        Driver::Sqlite => "sqlite",
    };
    let mut actual = Map::new();
    for table in TABLES {
        actual.insert(table.to_owned(), reported(table).await?);
    }
    let actual = Value::Object(actual);
    let meta: Option<String> = cabinet::tables::table(cabinet::tables::META)
        .filter(db::col("key").eq("schema_version"))
        .value("value")
        .await?;
    assert_eq!(meta.as_deref(), Some("2"));

    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../spec/conformance/schema.json");
    let mut file: Value = serde_json::from_str(&std::fs::read_to_string(&path)?)?;
    check_logical(&file["tables"], &actual);
    if std::env::var_os("CABINET_WRITE_CONFORMANCE").is_some() {
        file["drivers"][driver] = actual;
        std::fs::write(&path, serde_json::to_string_pretty(&file)? + "\n")?;
        return Ok(());
    }
    assert_eq!(
        file["drivers"][driver], actual,
        "the {driver} tables differ from schema.json; run with CABINET_WRITE_CONFORMANCE=1 after a deliberate change"
    );
    Ok(())
}
