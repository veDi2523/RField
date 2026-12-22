use gloo_net::http::Request;
use serde::Deserialize;

use crate::config::{SUPABASE_ANON_KEY, SUPABASE_URL};
use crate::models::{Consumer, NewConsumer, RedownloadRequest};

const PAGE_SIZE: usize = 1000;

#[derive(Debug, Deserialize)]
struct VersionRow {
    id: i64,
    updated_at: Option<String>,
}

fn consumers_base_url() -> String {
    format!("{}/rest/v1/consumers", SUPABASE_URL.trim_end_matches('/'))
}

fn requests_base_url() -> String {
    format!(
        "{}/rest/v1/redownload_requests",
        SUPABASE_URL.trim_end_matches('/')
    )
}

fn settings_base_url() -> String {
    format!("{}/rest/v1/app_settings", SUPABASE_URL.trim_end_matches('/'))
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

/// Submits a new pending re-download request from a technician's device.
pub async fn submit_redownload_request(
    device_id: &str,
    device_label: &str,
) -> Result<RedownloadRequest, String> {
    let url = requests_base_url();
    let payload = serde_json::json!({
        "device_id": device_id,
        "device_label": device_label,
        "status": "pending",
    })
    .to_string();

    let resp = Request::post(&url)
        .header("apikey", SUPABASE_ANON_KEY)
        .header("Authorization", &format!("Bearer {SUPABASE_ANON_KEY}"))
        .header("Content-Type", "application/json")
        .header("Prefer", "return=representation")
        .body(payload)
        .map_err(|e| format!("Failed to build request: {e}"))?
        .send()
        .await
        .map_err(|e| format!("Network error sending request: {e}"))?;

    if !resp.ok() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(format!("Failed to submit request (HTTP {status}): {body}"));
    }

    let rows: Vec<RedownloadRequest> = resp
        .json()
        .await
        .map_err(|e| format!("Failed to parse request response: {e}"))?;

    rows.into_iter()
        .next()
        .ok_or_else(|| "Server did not return created request.".to_string())
}

/// Fetches the most recent re-download request for a specific device.
pub async fn fetch_device_latest_request(
    device_id: &str,
) -> Result<Option<RedownloadRequest>, String> {
    let url = format!(
        "{}?select=id,device_id,device_label,status,requested_at&device_id=eq.{device_id}&order=id.desc&limit=1",
        requests_base_url()
    );

    let resp = Request::get(&url)
        .header("apikey", SUPABASE_ANON_KEY)
        .header("Authorization", &format!("Bearer {SUPABASE_ANON_KEY}"))
        .send()
        .await
        .map_err(|e| format!("Network error checking request status: {e}"))?;

    if !resp.ok() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(format!("Status check failed (HTTP {status}): {body}"));
    }

    let rows: Vec<RedownloadRequest> = resp
        .json()
        .await
        .map_err(|e| format!("Failed to parse status response: {e}"))?;

    Ok(rows.into_iter().next())
}

/// Auto-rejects any pending re-download requests older than 24 hours.
pub async fn expire_stale_requests() -> Result<(), String> {
    let now_ms = js_sys::Date::now();
    let cutoff_ms = now_ms - (24.0 * 60.0 * 60.0 * 1000.0);
    let cutoff_iso = js_sys::Date::new(&cutoff_ms.into())
        .to_iso_string()
        .as_string()
        .unwrap_or_default();
    let now_iso = js_sys::Date::new_0()
        .to_iso_string()
        .as_string()
        .unwrap_or_default();

    let url = format!(
        "{}?status=eq.pending&requested_at=lt.{cutoff_iso}",
        requests_base_url()
    );
    let payload = serde_json::json!({
        "status": "rejected",
        "resolved_at": now_iso,
    })
    .to_string();

    let resp = Request::patch(&url)
        .header("apikey", SUPABASE_ANON_KEY)
        .header("Authorization", &format!("Bearer {SUPABASE_ANON_KEY}"))
        .header("Content-Type", "application/json")
        .header("Prefer", "return=minimal")
        .body(payload)
        .map_err(|e| format!("Failed to build expire request: {e}"))?
        .send()
        .await
        .map_err(|e| format!("Network error expiring stale requests: {e}"))?;

    if !resp.ok() {
        let status_code = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(format!("Failed to expire requests (HTTP {status_code}): {body}"));
    }

    Ok(())
}

/// Fetches all pending re-download requests (auto-expiring ones older than 24h first).
pub async fn fetch_pending_requests() -> Result<Vec<RedownloadRequest>, String> {
    let _ = expire_stale_requests().await;
    let url = format!(
        "{}?select=id,device_id,device_label,status,requested_at&status=eq.pending&order=id.desc",
        requests_base_url()
    );

    let resp = Request::get(&url)
        .header("apikey", SUPABASE_ANON_KEY)
        .header("Authorization", &format!("Bearer {SUPABASE_ANON_KEY}"))
        .send()
        .await
        .map_err(|e| format!("Network error loading requests: {e}"))?;

    if !resp.ok() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(format!("Failed to load requests (HTTP {status}): {body}"));
    }

    resp.json()
        .await
        .map_err(|e| format!("Failed to parse requests: {e}"))
}

/// Updates a re-download request status (`approved`, `rejected`, or `used`).
pub async fn update_request_status(id: i64, status: &str) -> Result<(), String> {
    let url = format!("{}?id=eq.{id}", requests_base_url());
    let payload = serde_json::json!({
        "status": status,
        "resolved_at": js_sys::Date::new_0().to_iso_string().as_string(),
    })
    .to_string();

    let resp = Request::patch(&url)
        .header("apikey", SUPABASE_ANON_KEY)
        .header("Authorization", &format!("Bearer {SUPABASE_ANON_KEY}"))
        .header("Content-Type", "application/json")
        .header("Prefer", "return=minimal")
        .body(payload)
        .map_err(|e| format!("Failed to build update request: {e}"))?
        .send()
        .await
        .map_err(|e| format!("Network error updating request: {e}"))?;

    if !resp.ok() {
        let status_code = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(format!("Failed to update request (HTTP {status_code}): {body}"));
    }

    Ok(())
}

#[derive(Debug, Deserialize)]
struct SettingRow {
    value: String,
}

/// Fetches the configured Google Form URL from `app_settings`.
pub async fn fetch_google_form_url() -> Result<Option<String>, String> {
    let url = format!(
        "{}?select=value&key=eq.google_form_url&limit=1",
        settings_base_url()
    );

    let resp = Request::get(&url)
        .header("apikey", SUPABASE_ANON_KEY)
        .header("Authorization", &format!("Bearer {SUPABASE_ANON_KEY}"))
        .send()
        .await
        .map_err(|e| format!("Network error fetching form link: {e}"))?;

    if !resp.ok() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(format!("Failed to fetch form link (HTTP {status}): {body}"));
    }

    let rows: Vec<SettingRow> = resp
        .json()
        .await
        .map_err(|e| format!("Failed to parse form link: {e}"))?;

    Ok(rows
        .into_iter()
        .next()
        .map(|r| r.value.trim().to_string())
        .filter(|v| !v.is_empty()))
}

/// Saves/updates the Google Form URL in `app_settings` (upsert).
pub async fn save_google_form_url(new_url: &str) -> Result<(), String> {
    let url = format!("{}?on_conflict=key", settings_base_url());
    let now_iso = js_sys::Date::new_0()
        .to_iso_string()
        .as_string()
        .unwrap_or_default();
    let payload = serde_json::json!({
        "key": "google_form_url",
        "value": new_url.trim(),
        "updated_at": now_iso,
    })
    .to_string();

    let resp = Request::post(&url)
        .header("apikey", SUPABASE_ANON_KEY)
        .header("Authorization", &format!("Bearer {SUPABASE_ANON_KEY}"))
        .header("Content-Type", "application/json")
        .header("Prefer", "resolution=merge-duplicates,return=minimal")
        .body(payload)
        .map_err(|e| format!("Failed to build save form request: {e}"))?
        .send()
        .await
        .map_err(|e| format!("Network error saving form link: {e}"))?;

    if !resp.ok() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(format!("Failed to save form link (HTTP {status}): {body}"));
    }

    Ok(())
}
