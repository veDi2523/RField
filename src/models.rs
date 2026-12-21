use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Consumer {
    pub id: i64,
    pub meter_no: Option<String>,
    pub consumer_no: Option<String>,
    pub consumer_name: Option<String>,
    pub consumer_address: Option<String>,
    pub sub_division: Option<String>,
    pub mobile_no: Option<String>,
    pub mi_lat: Option<f64>,
    pub mi_long: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct NewConsumer {
    pub meter_no: String,
    pub consumer_no: String,
    pub consumer_name: String,
    pub consumer_address: String,
    pub sub_division: String,
    pub mobile_no: String,
    pub mi_lat: Option<f64>,
    pub mi_long: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct RedownloadRequest {
    pub id: i64,
    pub device_id: String,
    pub device_label: Option<String>,
    pub status: String,
    pub requested_at: Option<String>,
}

/// Trims leading/trailing whitespace and collapses internal whitespace runs into a single space.
pub fn normalize_whitespace(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Normalizes a sub-division string so duplicates with extra spaces don't appear.
pub fn normalize_sub_division(s: &str) -> String {
    normalize_whitespace(s)
}

/// Returns a case-insensitive key for comparing/deduplicating sub-divisions.
pub fn sub_division_key(s: &str) -> String {
    normalize_sub_division(s).to_ascii_lowercase()
}

/// Preserves leading zeros and strips a trailing `.0` (e.g., `"076000098803.0"` -> `"076000098803"`).
pub fn clean_id_string(s: &str) -> String {
    let trimmed = s.trim();
    if let Some(stem) = trimmed.strip_suffix(".0") {
        if !stem.is_empty() && stem.chars().all(|c| c.is_ascii_digit()) {
            return stem.to_string();
        }
    }
    trimmed.to_string()
}

/// Validates latitude & longitude, rejecting None, NaN, infinite, zero, and out-of-range coordinates.
pub fn valid_coords(lat: Option<f64>, lng: Option<f64>) -> Option<(f64, f64)> {
    let (lat, lng) = (lat?, lng?);
    if !lat.is_finite() || !lng.is_finite() {
        return None;
    }
    if lat == 0.0 || lng == 0.0 {
        return None;
    }
    if !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lng) {
        return None;
    }
    Some((lat, lng))
}

/// Returns Some(phone) if the mobile number is non-empty and not all zeros.
pub fn valid_phone(mobile: Option<&str>) -> Option<String> {
    let raw = mobile?.trim();
    if raw.is_empty() {
        return None;
    }
    let has_nonzero_digit = raw.chars().any(|c| c.is_ascii_digit() && c != '0');
    if !has_nonzero_digit {
        return None;
    }
    Some(raw.to_string())
}

impl Consumer {
    pub fn meter_no_str(&self) -> &str {
        self.meter_no.as_deref().unwrap_or("").trim()
    }

    pub fn consumer_no_str(&self) -> &str {
        self.consumer_no.as_deref().unwrap_or("").trim()
    }

    pub fn consumer_name_str(&self) -> &str {
        self.consumer_name.as_deref().unwrap_or("").trim()
    }

    pub fn consumer_address_str(&self) -> &str {
        self.consumer_address.as_deref().unwrap_or("").trim()
    }

    pub fn sub_division_normalized(&self) -> String {
        normalize_sub_division(self.sub_division.as_deref().unwrap_or(""))
    }

    pub fn sub_division_key(&self) -> String {
        sub_division_key(self.sub_division.as_deref().unwrap_or(""))
    }

    pub fn mobile_no_str(&self) -> &str {
        self.mobile_no.as_deref().unwrap_or("").trim()
    }

    pub fn coords(&self) -> Option<(f64, f64)> {
        valid_coords(self.mi_lat, self.mi_long)
    }

    pub fn phone(&self) -> Option<String> {
        valid_phone(self.mobile_no.as_deref())
    }

    pub fn matches_search(&self, query_lower: &str) -> bool {
        if query_lower.is_empty() {
            return true;
        }
        self.meter_no_str().to_ascii_lowercase().contains(query_lower)
            || self.consumer_no_str().to_ascii_lowercase().contains(query_lower)
            || self.consumer_name_str().to_ascii_lowercase().contains(query_lower)
            || self.consumer_address_str().to_ascii_lowercase().contains(query_lower)
            || self.sub_division_key().contains(query_lower)
            || self.mobile_no_str().to_ascii_lowercase().contains(query_lower)
    }
}
