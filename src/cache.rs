use serde::{Deserialize, Serialize};

use crate::models::Consumer;

const CACHE_KEY: &str = "rfield_consumers_cache_v1";
const DEVICE_ID_KEY: &str = "rfield_device_id_v1";
const TECH_NAME_KEY: &str = "rfield_tech_name_v1";
const ADMIN_UNLOCK_KEY: &str = "rfield_admin_unlocked_v1";
const GOOGLE_FORM_URL_KEY: &str = "rfield_google_form_url_v1";

pub const DEFAULT_GOOGLE_FORM_URL: &str = "https://docs.google.com/forms/d/e/1FAIpQLSepTB80gz0DPPAjt-bgWG590k2lWKdSZcY0_BPvbGGMUpVTAw/viewform?embedded=true";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CachedDataset {
    pub version: String,
    pub synced_at_label: String,
    pub rows: Vec<Consumer>,
}

fn local_storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}

pub fn load_cache() -> Option<CachedDataset> {
    let storage = local_storage()?;
    let raw = storage.get_item(CACHE_KEY).ok().flatten()?;
    serde_json::from_str(&raw).ok()
}

pub fn save_cache(version: &str, rows: &[Consumer]) {
    let Some(storage) = local_storage() else {
        return;
    };
    let label = current_time_label();
    let payload = CachedDataset {
        version: version.to_string(),
        synced_at_label: label,
        rows: rows.to_vec(),
    };
    if let Ok(json) = serde_json::to_string(&payload) {
        let _ = storage.set_item(CACHE_KEY, &json);
    }
}

pub fn current_time_label() -> String {
    let date = js_sys::Date::new_0();
    let day = date.get_date();
    let month = date.get_month() + 1;
    let hours = date.get_hours();
    let minutes = date.get_minutes();
    format!("{day:02}/{month:02} {hours:02}:{minutes:02}")
}

/// Returns a persistent short ID unique to this device/browser.
pub fn get_or_create_device_id() -> String {
    if let Some(storage) = local_storage() {
        if let Ok(Some(existing)) = storage.get_item(DEVICE_ID_KEY) {
            if !existing.trim().is_empty() {
                return existing;
            }
        }
        let rand = (js_sys::Math::random() * 16_777_215.0) as u32;
        let id = format!("RF-{rand:06X}");
        let _ = storage.set_item(DEVICE_ID_KEY, &id);
        return id;
    }
    let rand = (js_sys::Math::random() * 16_777_215.0) as u32;
    format!("RF-{rand:06X}")
}

pub fn device_label() -> String {
    if let Some(name) = get_tech_name() {
        return name;
    }
    let now = current_time_label();
    format!("Device ({now})")
}

pub fn get_tech_name() -> Option<String> {
    let storage = local_storage()?;
    let name = storage.get_item(TECH_NAME_KEY).ok().flatten()?;
    let trimmed = name.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

pub fn save_tech_name(name: &str) {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return;
    }
    if let Some(storage) = local_storage() {
        let _ = storage.set_item(TECH_NAME_KEY, trimmed);
    }
}

pub fn is_admin_unlocked() -> bool {
    local_storage()
        .and_then(|s| s.get_item(ADMIN_UNLOCK_KEY).ok().flatten())
        .map(|v| v == "true")
        .unwrap_or(false)
}

pub fn set_admin_unlocked() {
    if let Some(storage) = local_storage() {
        let _ = storage.set_item(ADMIN_UNLOCK_KEY, "true");
    }
}

pub fn get_cached_form_url() -> String {
    local_storage()
        .and_then(|s| s.get_item(GOOGLE_FORM_URL_KEY).ok().flatten())
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| DEFAULT_GOOGLE_FORM_URL.to_string())
}

pub fn save_cached_form_url(url: &str) {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return;
    }
    if let Some(storage) = local_storage() {
        let _ = storage.set_item(GOOGLE_FORM_URL_KEY, trimmed);
    }
}
