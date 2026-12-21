use std::collections::BTreeMap;

use wasm_bindgen_futures::spawn_local;
use web_sys::{HtmlInputElement, HtmlSelectElement};
use yew::prelude::*;

use crate::api::{fetch_all_consumers, fetch_latest_version};
use crate::cache::{current_time_label, load_cache, save_cache};
use crate::map;
use crate::models::Consumer;

#[derive(Properties, PartialEq)]
pub struct DashboardProps {
    pub is_dark: bool,
    pub on_toggle_theme: Callback<()>,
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

    // Initialize Leaflet map once on mount and destroy on unmount
    use_effect_with((), |_| {
        map::init_map("overviewMap");
        move || {
            map::destroy_map();
        }
    });

    // Helper: load from local cache first, then check 1-row version stamp on Supabase.
    // Only downloads the full dataset when a new upload is detected or no cache exists.
    {
        let consumers = consumers.clone();
        let loading = loading.clone();
        let syncing = syncing.clone();
        let sync_note = sync_note.clone();
        let error = error.clone();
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
                match fetch_latest_version().await {
                    Ok(remote_version_opt) => {
                        let remote_version = remote_version_opt.unwrap_or_else(|| "empty".to_string());
                        let cache_matches = cached
                            .as_ref()
                            .map(|c| c.version == remote_version && !c.rows.is_empty())
                            .unwrap_or(false);

                        if cache_matches {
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

    // Manual force re-download handler
    let on_manual_refresh = {
        let consumers = consumers.clone();
        let loading = loading.clone();
        let syncing = syncing.clone();
        let sync_note = sync_note.clone();
        let error = error.clone();
        Callback::from(move |_| {
            if *syncing {
                return;
            }
            let consumers = consumers.clone();
            let loading = loading.clone();
            let syncing = syncing.clone();
            let sync_note = sync_note.clone();
            let error = error.clone();
            syncing.set(true);
            sync_note.set("Re-downloading list...".to_string());
            spawn_local(async move {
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
                    }
                    Err(err) => {
                        if consumers.is_empty() {
                            error.set(Some(err));
                        } else {
                            sync_note.set("Download failed • Keeping saved copy".to_string());
                        }
                    }
                }
                loading.set(false);
                syncing.set(false);
            });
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
            <header>
                <h1>{ "Defective Meters Dashboard" }</h1>
                <div class="controls">
                    <input
                        type="text"
                        id="dashboardSearch"
                        class="search-bar"
                        placeholder="🔍 Search consumer, meter, address..."
                        value={(*search_query).clone()}
                        oninput={on_search_input}
                    />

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
                    <div class="kpi-container">
                        <div class="kpi-card">
                            <span class="kpi-title">{ "📋 Total Displayed" }</span>
                            <span class="kpi-value" id="kpiTotal">{ total_visible }</span>
                        </div>
                        <div class="kpi-card kpi-sync-card">
                            <span class="kpi-title">{ "💾 Offline Copy" }</span>
                            <span class="kpi-sync-note">{ (*sync_note).clone() }</span>
                        </div>
                        <button
                            type="button"
                            class="refresh-btn"
                            onclick={on_manual_refresh}
                            disabled={*syncing}
                            title="Force re-download latest data from server"
                        >
                            { if *syncing { "⏳ Syncing..." } else { "↻ Re-download" } }
                        </button>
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
                                    <div key={card_id} class={card_class} style={format!("order: {idx};")}>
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
                                                            "https://www.google.com/maps/dir/?api=1&destination={lat},{lng}"
                                                        );
                                                        html! {
                                                            <a href={dir_url} target="_blank" rel="noopener noreferrer" class="map-btn">
                                                                { "🧭 Directions" }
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

                <div class="map-column">
                    <div id="overviewMap"></div>
                </div>
            </div>
        </div>
    }
}
