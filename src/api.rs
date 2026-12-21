use gloo_net::http::Request;
use serde::Deserialize;

use crate::config::{SUPABASE_ANON_KEY, SUPABASE_URL};
use crate::models::{Consumer, NewConsumer};

const PAGE_SIZE: usize = 1000;

#[derive(Debug, Deserialize)]
struct VersionRow {
    id: i64,
    updated_at: Option<String>,
}

fn consumers_base_url() -> String {
    format!("{}/rest/v1/consumers", SUPABASE_URL.trim_end_matches('/'))
}

/// Fetches a tiny 1-row version stamp (`max id` + `updated_at`) to avoid
/// re-downloading the entire dataset when nothing new has been uploaded.
pub async fn fetch_latest_version() -> Result<Option<String>, String> {
    let url = format!(
        "{}?select=id,updated_at&order=id.desc&limit=1",
        consumers_base_url()
    );

    let resp = Request::get(&url)
        .header("apikey", SUPABASE_ANON_KEY)
        .header("Authorization", &format!("Bearer {SUPABASE_ANON_KEY}"))
        .send()
        .await
        .map_err(|e| format!("Network error checking for updates: {e}"))?;

    if !resp.ok() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(format!("Supabase version check failed (HTTP {status}): {body}"));
    }

    let rows: Vec<VersionRow> = resp
        .json()
        .await
        .map_err(|e| format!("Failed to parse version response: {e}"))?;

    Ok(rows.into_iter().next().map(|r| {
        format!(
            "{}|{}",
            r.id,
            r.updated_at.unwrap_or_default()
        )
    }))
}

/// Fetches ALL rows from `/rest/v1/consumers` in paginated batches of 1000 using the `Range` header.
pub async fn fetch_all_consumers() -> Result<Vec<Consumer>, String> {
    let mut all_rows: Vec<Consumer> = Vec::new();
    let mut start: usize = 0;

    loop {
        let end = start + PAGE_SIZE - 1;
        let url = format!(
            "{}?select=id,meter_no,consumer_no,consumer_name,consumer_address,sub_division,mobile_no,mi_lat,mi_long&order=id.asc",
            consumers_base_url()
        );

        let resp = Request::get(&url)
            .header("apikey", SUPABASE_ANON_KEY)
            .header("Authorization", &format!("Bearer {SUPABASE_ANON_KEY}"))
            .header("Range-Unit", "items")
            .header("Range", &format!("{start}-{end}"))
            .send()
            .await
            .map_err(|e| format!("Network error fetching consumers: {e}"))?;

        if !resp.ok() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(format!("Supabase GET failed (HTTP {status}): {body}"));
        }

        let batch: Vec<Consumer> = resp
            .json()
            .await
            .map_err(|e| format!("Failed to parse Supabase JSON response: {e}"))?;

        let count = batch.len();
        all_rows.extend(batch);

        if count < PAGE_SIZE {
            break;
        }
        start += PAGE_SIZE;
    }

    Ok(all_rows)
}

/// Deletes all rows from `/rest/v1/consumers` using `id=neq.0`.
pub async fn delete_all_consumers() -> Result<(), String> {
    let url = format!("{}?id=neq.0", consumers_base_url());
    let resp = Request::delete(&url)
        .header("apikey", SUPABASE_ANON_KEY)
        .header("Authorization", &format!("Bearer {SUPABASE_ANON_KEY}"))
        .send()
        .await
        .map_err(|e| format!("Network error deleting old rows: {e}"))?;

    if !resp.ok() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(format!("Supabase DELETE failed (HTTP {status}): {body}"));
    }

    Ok(())
}

/// Inserts a chunk of `NewConsumer` rows into `/rest/v1/consumers`.
pub async fn insert_consumers_chunk(rows: &[NewConsumer]) -> Result<(), String> {
    let url = consumers_base_url();
    let payload = serde_json::to_string(rows)
        .map_err(|e| format!("Failed to serialize batch: {e}"))?;

    let resp = Request::post(&url)
        .header("apikey", SUPABASE_ANON_KEY)
        .header("Authorization", &format!("Bearer {SUPABASE_ANON_KEY}"))
        .header("Content-Type", "application/json")
        .header("Prefer", "return=minimal")
        .body(payload)
        .map_err(|e| format!("Failed to build POST request: {e}"))?
        .send()
        .await
        .map_err(|e| format!("Network error uploading batch: {e}"))?;

    if !resp.ok() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(format!("Supabase POST failed (HTTP {status}): {body}"));
    }

    Ok(())
}
