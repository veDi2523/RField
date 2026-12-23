use std::collections::BTreeMap;

use wasm_bindgen::closure::Closure;
use wasm_bindgen::JsValue;
use wasm_bindgen_futures::spawn_local;
use web_sys::{HtmlInputElement, HtmlSelectElement};
use yew::prelude::*;

use crate::api::{
    expire_stale_requests, fetch_all_consumers, fetch_device_latest_request, fetch_google_form_url,
    fetch_latest_version, fetch_pending_requests, submit_redownload_request, update_request_status,
};
use crate::cache::{
    current_time_label, device_label, get_cached_form_url, get_or_create_device_id, get_tech_name,
    is_admin_unlocked, load_cache, save_cache, save_cached_form_url, save_tech_name,
    set_admin_unlocked,
};

const ADMIN_UNLOCK_CODE: &str = "8638710946VENUS";
use crate::map;
use crate::models::Consumer;

#[derive(Properties, PartialEq)]
pub struct DashboardProps {
    pub is_dark: bool,
    pub on_toggle_theme: Callback<()>,
}

#[derive(Clone, PartialEq)]
enum RedownloadReqState {
    Idle,
    Pending(i64),
    Rejected,
}

#[function_component(DashboardPage)]
pub fn dashboard_page(props: &DashboardProps) -> Html {
    let consumers = use_state(Vec::<Consumer>::new);
    let loading = use_state(|| true);
    let syncing = use_state(|| false);
    let sync_note = use_state(|| String::from("Checking for updates..."));
    let error = use_state(|| Option::<String>::None);
    let search_query = use_state(String::new);
    let selected_subdiv = use_state(|| "all".to_string());
    let desktop_layout = use_state(|| true);
    let active_card_id = use_state(|| Option::<i64>::None);
    let device_id = use_memo((), |_| get_or_create_device_id());
    let req_state = use_state(|| RedownloadReqState::Idle);
    let tech_name = use_state(get_tech_name);
    let name_draft = use_state(String::new);
    let admin_unlocked = use_state(is_admin_unlocked);
    let admin_pending_count = use_state(|| 0usize);
    let google_form_url = use_state(get_cached_form_url);
    let map_fullscreen = use_state(|| false);

    // Initialize Leaflet map once on mount, wire dot-click & fullscreen toggle, and destroy on unmount
    {
        let active_card_id = active_card_id.clone();
        let map_fullscreen = map_fullscreen.clone();
        use_effect_with((), move |_| {
            map::init_map("overviewMap");
            let active_card_id = active_card_id.clone();
            let cb = Closure::<dyn Fn(f64)>::new(move |id: f64| {
                active_card_id.set(Some(id as i64));
            });
            let fs_state = map_fullscreen.clone();
            let fs_cb = Closure::<dyn Fn()>::new(move || {
                fs_state.set(!*fs_state);
            });
            map::set_on_marker_click(cb.as_ref());
            map::set_on_toggle_fullscreen(fs_cb.as_ref());
            move || {
                map::set_on_marker_click(&JsValue::NULL);
                map::set_on_toggle_fullscreen(&JsValue::NULL);
                map::destroy_map();
                drop(cb);
                drop(fs_cb);
            }
        });
    }

    // Notify Leaflet when fullscreen toggles so tiles redraw cleanly
    {
        let fs_val = *map_fullscreen;
        use_effect_with(fs_val, |&is_fs| {
            map::set_fullscreen_state(is_fs);
            || ()
        });
    }

    // Refresh Google Form link from Supabase (falls back to cached/default URL offline)
    {
        let google_form_url = google_form_url.clone();
        use_effect_with((), move |_| {
            spawn_local(async move {
                if let Ok(Some(url)) = fetch_google_form_url().await {
                    save_cached_form_url(&url);
                    google_form_url.set(url);
                }
            });
            || ()
        });
    }

    // Helper: load from local cache first, then check 1-row version stamp on Supabase.
    // Also checks if the admin approved a pending manual re-download request for this device.
    {
        let consumers = consumers.clone();
        let loading = loading.clone();
        let syncing = syncing.clone();
        let sync_note = sync_note.clone();
        let error = error.clone();
        let req_state = req_state.clone();
        let dev_id = (*device_id).clone();
        use_effect_with((), move |_| {
            let cached = load_cache();
            let has_cache = if let Some(ref c) = cached {
                consumers.set(c.rows.clone());
                loading.set(false);
                sync_note.set(format!("Saved {}", c.synced_at_label));
                true
            } else {
                false
            };

            spawn_local(async move {
                syncing.set(true);

                // 1. Auto-expire requests older than 24h, then check this device's latest request
                let _ = expire_stale_requests().await;
                let mut approved_req_id: Option<i64> = None;
                if let Ok(Some(latest_req)) = fetch_device_latest_request(&dev_id).await {
                    match latest_req.status.as_str() {
                        "pending" => req_state.set(RedownloadReqState::Pending(latest_req.id)),
                        "approved" => approved_req_id = Some(latest_req.id),
                        "rejected" => req_state.set(RedownloadReqState::Rejected),
                        _ => req_state.set(RedownloadReqState::Idle),
                    }
                }

                // 2. Check 1-row server version stamp
                match fetch_latest_version().await {
                    Ok(remote_version_opt) => {
                        let remote_version = remote_version_opt.unwrap_or_else(|| "empty".to_string());
                        let cache_matches = cached
                            .as_ref()
                            .map(|c| c.version == remote_version && !c.rows.is_empty())
                            .unwrap_or(false);

                        if cache_matches && approved_req_id.is_none() {
                            if let Some(c) = cached {
                                sync_note.set(format!("Up to date • Saved {}", c.synced_at_label));
                            }
                            error.set(None);
                        } else {
                            sync_note.set("Downloading latest list...".to_string());
                            match fetch_all_consumers().await {
                                Ok(rows) => {
                                    save_cache(&remote_version, &rows);
                                    let now = current_time_label();
                                    consumers.set(rows);
                                    sync_note.set(format!("Updated {now}"));
                                    error.set(None);
                                    if let Some(rid) = approved_req_id {
                                        let _ = update_request_status(rid, "used").await;
                                        req_state.set(RedownloadReqState::Idle);
                                    }
                                }
                                Err(err) => {
                                    if has_cache {
                                        sync_note.set("Offline • Showing saved copy".to_string());
                                    } else {
                                        error.set(Some(err));
                                    }
                                }
                            }
                        }
                    }
                    Err(err) => {
                        if has_cache {
                            sync_note.set("Offline • Showing saved copy".to_string());
                        } else {
                            error.set(Some(err));
                        }
                    }
                }
                loading.set(false);
                syncing.set(false);
            });
            || ()
        });
    }

    // When admin mode is unlocked on this device, load pending approval count for the badge
    {
        let admin_pending_count = admin_pending_count.clone();
        let unlocked = *admin_unlocked;
        use_effect_with(unlocked, move |&is_unlocked| {
            if is_unlocked {
                let admin_pending_count = admin_pending_count.clone();
                spawn_local(async move {
                    if let Ok(list) = fetch_pending_requests().await {
                        admin_pending_count.set(list.len());
                    }
                });
            }
            || ()
        });
    }

    // Manual force re-download (approval-gated) button
    let on_manual_refresh = {
        let consumers = consumers.clone();
        let loading = loading.clone();
        let syncing = syncing.clone();
        let sync_note = sync_note.clone();
        let error = error.clone();
        let req_state = req_state.clone();
        let dev_id = (*device_id).clone();
        Callback::from(move |_| {
            if *syncing {
                return;
            }
            let consumers = consumers.clone();
            let loading = loading.clone();
            let syncing = syncing.clone();
            let sync_note = sync_note.clone();
            let error = error.clone();
            let req_state = req_state.clone();
            let dev_id = dev_id.clone();
            let current_state = (*req_state).clone();

            syncing.set(true);
            spawn_local(async move {
                match current_state {
                    RedownloadReqState::Pending(_) => {
                        sync_note.set("Checking approval status...".to_string());
                        let _ = expire_stale_requests().await;
                        match fetch_device_latest_request(&dev_id).await {
                            Ok(Some(latest)) => match latest.status.as_str() {
                                "approved" => {
                                    sync_note.set("Approved! Re-downloading...".to_string());
                                    let remote_version = fetch_latest_version()
                                        .await
                                        .ok()
                                        .flatten()
                                        .unwrap_or_else(|| "manual".to_string());
                                    match fetch_all_consumers().await {
                                        Ok(rows) => {
                                            save_cache(&remote_version, &rows);
                                            let now = current_time_label();
                                            consumers.set(rows);
                                            sync_note.set(format!("Re-downloaded {now}"));
                                            error.set(None);
                                            let _ = update_request_status(latest.id, "used").await;
                                            req_state.set(RedownloadReqState::Idle);
                                        }
                                        Err(err) => {
                                            if consumers.is_empty() {
                                                error.set(Some(err));
                                            } else {
                                                sync_note.set("Download failed • Try again".to_string());
                                            }
                                        }
                                    }
                                }
                                "rejected" => {
                                    req_state.set(RedownloadReqState::Rejected);
                                    sync_note.set("Request rejected by admin".to_string());
                                }
                                _ => {
                                    req_state.set(RedownloadReqState::Pending(latest.id));
                                    sync_note.set("Waiting for admin approval...".to_string());
                                }
                            },
                            Ok(None) => {
                                req_state.set(RedownloadReqState::Idle);
                                sync_note.set("No active request found".to_string());
                            }
                            Err(_) => {
                                sync_note.set("Offline • Cannot check approval".to_string());
                            }
                        }
                    }
                    RedownloadReqState::Idle | RedownloadReqState::Rejected => {
                        sync_note.set("Sending re-download request...".to_string());
                        let label = device_label();
                        match submit_redownload_request(&dev_id, &label).await {
                            Ok(created) => {
                                req_state.set(RedownloadReqState::Pending(created.id));
                                sync_note.set(format!("Requested ({dev_id}) • Awaiting approval"));
                            }
                            Err(_) => {
                                sync_note.set("Could not send request (offline?)".to_string());
                            }
                        }
                    }
                }
                loading.set(false);
                syncing.set(false);
            });
        })
    };

    let on_locate_me = Callback::from(|_| {
        map::center_on_user();
    });

    let on_name_input = {
        let name_draft = name_draft.clone();
        Callback::from(move |e: InputEvent| {
            if let Some(input) = e.target_dyn_into::<HtmlInputElement>() {
                name_draft.set(input.value());
            }
        })
    };

    let on_save_name = {
        let tech_name = tech_name.clone();
        let name_draft = name_draft.clone();
        Callback::from(move |e: SubmitEvent| {
            e.prevent_default();
            let trimmed = name_draft.trim().to_string();
            if !trimmed.is_empty() {
                save_tech_name(&trimmed);
                tech_name.set(Some(trimmed));
            }
        })
    };

    // Build deduplicated, trimmed sub-division dropdown options (case-insensitive dedup)
    let sub_divisions: Vec<(String, String)> = {
        let mut by_key: BTreeMap<String, String> = BTreeMap::new();
        for c in consumers.iter() {
            let norm = c.sub_division_normalized();
            if !norm.is_empty() {
                let key = norm.to_ascii_lowercase();
                by_key.entry(key).or_insert(norm);
            }
        }
        let mut list: Vec<(String, String)> = by_key.into_iter().collect();
        list.sort_by(|a, b| a.1.to_ascii_lowercase().cmp(&b.1.to_ascii_lowercase()));
        list
    };

    // Filter rows by sub-division and search query
    let query_lower = search_query.trim().to_ascii_lowercase();
    let filtered: Vec<Consumer> = consumers
        .iter()
        .filter(|c| {
            let match_subdiv =
                *selected_subdiv == "all" || c.sub_division_key() == *selected_subdiv;
            match_subdiv && c.matches_search(&query_lower)
        })
        .cloned()
        .collect();

    // Sync Leaflet markers whenever filtered list changes
    {
        let filtered_for_map = filtered.clone();
        let active_card_id_state = active_card_id.clone();
        use_effect_with(
            (filtered_for_map, (*selected_subdiv).clone(), (*search_query).clone()),
            move |(rows, _, _)| {
                map::clear_markers();
                let mut valid_count = 0usize;
                for c in rows.iter() {
                    if let Some((lat, lng)) = c.coords() {
                        map::add_marker(c.id as f64, lat, lng, c.meter_no_str(), c.consumer_name_str());
                        valid_count += 1;
                    }
                }
                if valid_count > 0 {
                    map::fit_bounds();
                }
                // Reset active marker if it's no longer in the filtered list
                if let Some(active_id) = *active_card_id_state {
                    if !rows.iter().any(|r| r.id == active_id) {
                        active_card_id_state.set(None);
                    }
                }
                || ()
            },
        );
    }

    let on_search_input = {
        let search_query = search_query.clone();
        Callback::from(move |e: InputEvent| {
            if let Some(input) = e.target_dyn_into::<HtmlInputElement>() {
                search_query.set(input.value());
            }
        })
    };

    let on_search_submit = {
        let search_query = search_query.clone();
        let admin_unlocked = admin_unlocked.clone();
        Callback::from(move |e: SubmitEvent| {
            e.prevent_default();
            if search_query.trim() == ADMIN_UNLOCK_CODE {
                set_admin_unlocked();
                admin_unlocked.set(true);
                search_query.set(String::new());
            }
        })
    };

    let on_subdiv_change = {
        let selected_subdiv = selected_subdiv.clone();
        Callback::from(move |e: Event| {
            if let Some(select) = e.target_dyn_into::<HtmlSelectElement>() {
                selected_subdiv.set(select.value());
            }
        })
    };

    let on_toggle_layout = {
        let desktop_layout = desktop_layout.clone();
        Callback::from(move |_| {
            desktop_layout.set(!*desktop_layout);
        })
    };

    let on_theme_click = {
        let cb = props.on_toggle_theme.clone();
        Callback::from(move |_| cb.emit(()))
    };

    let grid_class = if *desktop_layout {
        "cards-grid desktop-layout"
    } else {
        "cards-grid"
    };

    let view_btn_class = if *desktop_layout {
        "view-btn active-view"
    } else {
        "view-btn"
    };

    let view_btn_label = if *desktop_layout {
        "Desktop Grid"
    } else {
        "Mobile Stack"
    };

    let total_visible = filtered.len();

    html! {
        <div class="container">
            {
                if tech_name.is_none() {
                    let can_submit = !name_draft.trim().is_empty();
                    html! {
                        <div class="name-modal-backdrop">
                            <form class="name-modal-card" onsubmit={on_save_name}>
                                <h2 class="name-modal-title">{ "👋 Welcome to O&M Field Visit" }</h2>
                                <p class="name-modal-sub">
                                    { "Enter your name once so your admin can easily identify your device when approving requests." }
                                </p>
                                <input
                                    type="text"
                                    class="search-bar name-modal-input"
                                    placeholder="Your full name (e.g. Rahul Das)"
                                    value={(*name_draft).clone()}
                                    oninput={on_name_input}
                                    autofocus=true
                                    required=true
                                />
                                <button type="submit" class="publish-btn name-modal-btn" disabled={!can_submit}>
                                    { "Continue" }
                                </button>
                            </form>
                        </div>
                    }
                } else {
                    html! {}
                }
            }
            <header>
                <div class="header-title-row">
                    <h1>{ "O&M Field Visit" }</h1>
                    {
                        if *admin_unlocked {
                            let badge = *admin_pending_count;
                            html! {
                                <a href="#/upload" class="admin-pill-btn" title="Open Admin & Approvals Panel">
                                    { "🔐 Admin" }
                                    {
                                        if badge > 0 {
                                            html! { <span class="admin-notif-badge">{ badge }</span> }
                                        } else {
                                            html! {}
                                        }
                                    }
                                </a>
                            }
                        } else {
                            html! {}
                        }
                    }
                </div>
                <div class="controls">
                    <form class="search-form" onsubmit={on_search_submit}>
                        <input
                            type="text"
                            id="dashboardSearch"
                            class="search-bar"
                            placeholder="🔍 Search consumer, meter, address..."
                            value={(*search_query).clone()}
                            oninput={on_search_input}
                        />
                    </form>

                    <select
                        id="subdivFilter"
                        value={(*selected_subdiv).clone()}
                        onchange={on_subdiv_change}
                    >
                        <option value="all">{ "📁 All Sub-divisions" }</option>
                        { for sub_divisions.iter().map(|(key, label)| {
                            let is_selected = *selected_subdiv == *key;
                            html! {
                                <option key={key.clone()} value={key.clone()} selected={is_selected}>
                                    { label.clone() }
                                </option>
                            }
                        }) }
                    </select>

                    <button id="viewBtn" class={view_btn_class} onclick={on_toggle_layout}>
                        { view_btn_label }
                    </button>
                    <button
                        class="theme-toggle-btn"
                        onclick={on_theme_click}
                        title={if props.is_dark { "Switch to Light Theme" } else { "Switch to Dark Theme" }}
                    >
                        { "🌓" }
                    </button>
                </div>
            </header>

            <div class="dashboard-workspace">
                <div class="list-column">
                    <div class="kpi-container sticky-controls">
                        <div class="kpi-row">
                            <div class="kpi-card">
                                <span class="kpi-title">{ "📋 Total Displayed" }</span>
                                <span class="kpi-value" id="kpiTotal">{ total_visible }</span>
                            </div>
                            <div class="kpi-card kpi-sync-card">
                                <span class="kpi-title">{ "💾 Offline Copy" }</span>
                                <span class="kpi-sync-note">{ (*sync_note).clone() }</span>
                            </div>
                        </div>
                        <div class="kpi-row kpi-actions-row">
                            <button
                                type="button"
                                class="refresh-btn"
                                onclick={on_manual_refresh}
                                disabled={*syncing}
                                title="Request permission from admin to re-download data"
                            >
                                {
                                    if *syncing {
                                        "⏳ Working...".to_string()
                                    } else {
                                        match &*req_state {
                                            RedownloadReqState::Idle => "↻ Redownload".to_string(),
                                            RedownloadReqState::Pending(_) => "⏳ Check".to_string(),
                                            RedownloadReqState::Rejected => "↻ Re-request".to_string(),
                                        }
                                    }
                                }
                            </button>
                            <button
                                type="button"
                                class="btn-locate"
                                onclick={on_locate_me}
                                title="Center map on your current location"
                            >
                                { "📍 My Location" }
                            </button>
                            <a
                                href={(*google_form_url).clone()}
                                target="_blank"
                                rel="noopener noreferrer"
                                class="btn-form"
                                title="Open Google Form in browser (supports photo uploads)"
                            >
                                { "📝 Form" }
                            </a>
                        </div>
                    </div>

                    {
                        if *loading {
                            html! {
                                <div class="status-card">
                                    { "Loading defective meters from Supabase..." }
                                </div>
                            }
                        } else if let Some(err) = (*error).as_ref() {
                            html! {
                                <div class="status-card error">
                                    { format!("Error loading data: {err}") }
                                </div>
                            }
                        } else if filtered.is_empty() {
                            html! {
                                <div class="status-card">
                                    { "No matching records found." }
                                </div>
                            }
                        } else {
                            let render_card = |idx: usize, c: &Consumer| -> Html {
                                let card_id = c.id;
                                let is_active = *active_card_id == Some(card_id);
                                let card_class = if is_active { "card active" } else { "card" };
                                let subdiv_label = c.sub_division_normalized();
                                let coords = c.coords();
                                let phone = c.phone();

                                let on_header_click = {
                                    let active_card_id = active_card_id.clone();
                                    let has_coords = coords.is_some();
                                    Callback::from(move |_| {
                                        if is_active {
                                            active_card_id.set(None);
                                            map::clear_active_marker();
                                        } else {
                                            active_card_id.set(Some(card_id));
                                            if has_coords {
                                                map::focus_marker(card_id as f64);
                                            } else {
                                                map::clear_active_marker();
                                            }
                                        }
                                    })
                                };

                                html! {
                                    <div key={card_id} id={format!("meter-card-{card_id}")} class={card_class} style={format!("order: {idx};")}>
                                        <div class="dynamic-index">{ format!("#{}", idx + 1) }</div>

                                        <div class="card-header" onclick={on_header_click}>
                                            <div class="header-left">
                                                <span class="meter-title">
                                                    { format!("⚡ Meter: {}", c.meter_no_str()) }
                                                </span>
                                            </div>
                                            <div class="header-right">
                                                <span class="badge">{ subdiv_label.clone() }</span>
                                                <span class="arrow">{ "▼" }</span>
                                            </div>
                                        </div>

                                        <div class="card-body">
                                            <div class="details-grid">
                                                <p><strong>{ "Meter No" }</strong><span>{ c.meter_no_str().to_string() }</span></p>
                                                <p><strong>{ "Consumer No" }</strong><span>{ c.consumer_no_str().to_string() }</span></p>
                                                <p><strong>{ "Consumer Name" }</strong><span>{ c.consumer_name_str().to_string() }</span></p>
                                                <p><strong>{ "Sub-Division" }</strong><span>{ subdiv_label }</span></p>
                                                <p><strong>{ "Mobile No" }</strong><span>{ c.mobile_no_str().to_string() }</span></p>
                                                <p class="full-width"><strong>{ "Address" }</strong><span>{ c.consumer_address_str().to_string() }</span></p>
                                            </div>

                                            <div class="action-container">
                                                {
                                                    if let Some((lat, lng)) = coords {
                                                        let dir_url = format!(
                                                            "https://www.google.com/maps/dir/?api=1&destination={lat},{lng}&travelmode=driving&dir_action=navigate"
                                                        );
                                                        html! {
                                                            <a href={dir_url} target="_blank" rel="noopener noreferrer" class="map-btn">
                                                                { "🧭 Navigate" }
                                                            </a>
                                                        }
                                                    } else {
                                                        html! {
                                                            <button type="button" class="map-btn disabled" disabled=true>
                                                                { "🧭 No Location" }
                                                            </button>
                                                        }
                                                    }
                                                }

                                                {
                                                    if let Some(tel) = phone {
                                                        html! {
                                                            <a href={format!("tel:{tel}")} class="call-btn">
                                                                { "📞 Call" }
                                                            </a>
                                                        }
                                                    } else {
                                                        html! {
                                                            <button type="button" class="call-btn disabled" disabled=true>
                                                                { "📞 No Phone" }
                                                            </button>
                                                        }
                                                    }
                                                }
                                            </div>
                                        </div>
                                    </div>
                                }
                            };

                            html! {
                                <div id="cardsGrid" class={grid_class}>
                                    <div class="cards-col">
                                        { for filtered.iter().enumerate().filter(|(idx, _)| idx % 2 == 0).map(|(idx, c)| render_card(idx, c)) }
                                    </div>
                                    <div class="cards-col">
                                        { for filtered.iter().enumerate().filter(|(idx, _)| idx % 2 == 1).map(|(idx, c)| render_card(idx, c)) }
                                    </div>
                                </div>
                            }
                        }
                    }
                </div>

                <div class={if *map_fullscreen { "map-column map-fullscreen" } else { "map-column" }}>
                    <div id="overviewMap"></div>
                    {
                        if *map_fullscreen {
                            let selected_opt = (*active_card_id)
                                .and_then(|aid| filtered.iter().find(|c| c.id == aid))
                                .or_else(|| filtered.first());
                            let form_url_fs = (*google_form_url).clone();
                            let map_fs_exit = map_fullscreen.clone();
                            html! {
                                <div class="fs-side-panel">
                                    <div class="fs-panel-header">
                                        <span class="fs-panel-title">
                                            { format!("⚡ Meters ({})", filtered.len()) }
                                        </span>
                                        <div class="fs-panel-header-actions">
                                            <a
                                                href={form_url_fs.clone()}
                                                target="_blank"
                                                rel="noopener noreferrer"
                                                class="fs-form-chip"
                                            >
                                                { "📝 Form" }
                                            </a>
                                            <button
                                                type="button"
                                                class="fs-close-btn"
                                                onclick={Callback::from(move |_| map_fs_exit.set(false))}
                                            >
                                                { "✕ Exit" }
                                            </button>
                                        </div>
                                    </div>
                                    {
                                        if let Some(c) = selected_opt {
                                            let nav_opt = c.coords().map(|(lat, lng)| {
                                                format!("https://www.google.com/maps/dir/?api=1&destination={lat},{lng}&travelmode=driving&dir_action=navigate")
                                            });
                                            let phone_opt = c.phone();
                                            html! {
                                                <div class="fs-selected-card">
                                                    <div class="fs-selected-top">
                                                        <strong>{ format!("⚡ {}", c.meter_no_str()) }</strong>
                                                        <span class="badge">{ c.sub_division_normalized() }</span>
                                                    </div>
                                                    <div class="fs-selected-name">{ c.consumer_name_str().to_string() }</div>
                                                    <div class="fs-selected-sub">
                                                        { format!("C.No: {} • {}", c.consumer_no_str(), c.consumer_address_str()) }
                                                    </div>
                                                    <div class="fs-selected-actions">
                                                        {
                                                            if let Some(nav_url) = nav_opt {
                                                                html! {
                                                                    <a href={nav_url} target="_blank" rel="noopener noreferrer" class="map-btn">
                                                                        { "🧭 Navigate" }
                                                                    </a>
                                                                }
                                                            } else {
                                                                html! {
                                                                    <button type="button" class="map-btn disabled" disabled=true>
                                                                        { "🧭 No GPS" }
                                                                    </button>
                                                                }
                                                            }
                                                        }
                                                        {
                                                            if let Some(tel) = phone_opt {
                                                                html! {
                                                                    <a href={format!("tel:{tel}")} class="call-btn">
                                                                        { "📞 Call" }
                                                                    </a>
                                                                }
                                                            } else {
                                                                html! {
                                                                    <button type="button" class="call-btn disabled" disabled=true>
                                                                        { "📞 No Phone" }
                                                                    </button>
                                                                }
                                                            }
                                                        }
                                                        <a href={form_url_fs.clone()} target="_blank" rel="noopener noreferrer" class="btn-form fs-inline-form">
                                                            { "📝 Form" }
                                                        </a>
                                                    </div>
                                                </div>
                                            }
                                        } else {
                                            html! {}
                                        }
                                    }
                                    <div class="fs-cards-list">
                                        { for filtered.iter().enumerate().map(|(i, c)| {
                                            let cid = c.id;
                                            let is_sel = *active_card_id == Some(cid);
                                            let has_c = c.coords().is_some();
                                            let active_card_id = active_card_id.clone();
                                            let on_pick = Callback::from(move |_| {
                                                active_card_id.set(Some(cid));
                                                if has_c {
                                                    map::focus_marker(cid as f64);
                                                } else {
                                                    map::clear_active_marker();
                                                }
                                            });
                                            html! {
                                                <button
                                                    key={cid}
                                                    type="button"
                                                    class={if is_sel { "fs-card-item active" } else { "fs-card-item" }}
                                                    onclick={on_pick}
                                                >
                                                    <span class="fs-item-idx">{ format!("#{}", i + 1) }</span>
                                                    <span class="fs-item-main">
                                                        <strong>{ c.meter_no_str().to_string() }</strong>
                                                        <small>{ c.consumer_name_str().to_string() }</small>
                                                    </span>
                                                </button>
                                            }
                                        }) }
                                    </div>
                                </div>
                            }
                        } else {
                            html! {}
                        }
                    }
                </div>
            </div>
        </div>
    }
}
