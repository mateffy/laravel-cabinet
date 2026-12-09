use cabinet::HasReferencesExt;
use laravel::prelude::*;
use serde_json::Value;

use crate::models::{Contact, ContactRef};

/// Attaches an entry to a role of a contact: `{ "contact": 1, "role": "logo", "entry": "<id>" }`.
/// Registered only when `CABINET_E2E` is set, for the end-to-end test.
pub async fn attach(request: Request) -> laravel::Result<StatusCode> {
    let body: Value = request.parse()?;
    let id = body
        .get("contact")
        .and_then(Value::as_i64)
        .ok_or_else(|| laravel::Error::msg("the body needs `contact`"))?;
    let contact = Contact::find(id)
        .await?
        .ok_or_else(|| laravel::Error::msg(format!("no contact `{id}`")))?;
    let role = match body.get("role").and_then(Value::as_str) {
        Some("logo") => ContactRef::Logo,
        Some("contract") => ContactRef::Contract,
        other => return Err(laravel::Error::msg(format!("no role `{}`", other.unwrap_or("")))),
    };
    let id = body
        .get("entry")
        .and_then(Value::as_str)
        .ok_or_else(|| laravel::Error::msg("the body needs `entry`"))?;
    let entry = cabinet::Entry::find_or_fail(id)
        .await
        .map_err(cabinet::Error::into_laravel)?;
    contact.references(role).attach_for(&request, &entry).await?;
    Ok(StatusCode::NO_CONTENT)
}
