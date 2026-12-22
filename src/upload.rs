use std::collections::BTreeSet;

use gloo_file::futures::read_as_bytes;
use gloo_file::File as GlooFile;
use wasm_bindgen_futures::spawn_local;
use web_sys::{DragEvent, HtmlInputElement};
use yew::prelude::*;

use crate::api::{
    delete_all_consumers, fetch_google_form_url, fetch_pending_requests, insert_consumers_chunk,
    save_google_form_url, update_request_status,
};
use crate::cache::{get_cached_form_url, save_cached_form_url};
use crate::models::{sub_division_key, valid_coords, NewConsumer, RedownloadRequest};
use crate::parser::parse_file_bytes;

const UPLOAD_CHUNK_SIZE: usize = 500;

#[derive(Properties, PartialEq)]
pub struct UploadProps {
    pub is_dark: bool,
    pub on_toggle_theme: Callback<()>,
}

#[derive(Clone, PartialEq)]
enum StatusKind {
    Idle,
    Info(String),
    Success(String),
    Error(String),
}

#[function_component(UploadPage)]
pub fn upload_page(props: &UploadProps) -> Html {
    let parsed_rows = use_state(Vec::<NewConsumer>::new);
    let selected_file_name = use_state(|| Option::<String>::None);
    let is_dragging = use_state(|| false);
    let is_publishing = use_state(|| false);
    let progress_pct = use_state(|| 0u32);
    let progress_text = use_state(String::new);
    let status = use_state(|| StatusKind::Idle);
    let pending_requests = use_state(Vec::<RedownloadRequest>::new);
    let req_loading = use_state(|| false);
    let req_error = use_state(|| Option::<String>::None);
    let form_url_input = use_state(get_cached_form_url);
    let form_saving = use_state(|| false);
    let form_status = use_state(|| StatusKind::Idle);

    // Load current Google Form URL from Supabase when admin panel opens
    {
        let form_url_input = form_url_input.clone();
        use_effect_with((), move |_| {
            spawn_local(async move {
                if let Ok(Some(url)) = fetch_google_form_url().await {
                    save_cached_form_url(&url);
                    form_url_input.set(url);
                }
            });
            || ()
        });
    }

    let on_form_url_input = {
        let form_url_input = form_url_input.clone();
        Callback::from(move |e: InputEvent| {
            if let Some(input) = e.target_dyn_into::<HtmlInputElement>() {
                form_url_input.set(input.value());
            }
        })
    };

    let on_save_form_url = {
        let form_url_input = form_url_input.clone();
        let form_saving = form_saving.clone();
        let form_status = form_status.clone();
        Callback::from(move |e: SubmitEvent| {
            e.prevent_default();
            let trimmed = form_url_input.trim().to_string();
            if trimmed.is_empty() || (!trimmed.starts_with("http://") && !trimmed.starts_with("https://")) {
                form_status.set(StatusKind::Error(
                    "Please enter a valid URL starting with https:// or http://".to_string(),
                ));
                return;
            }
            if *form_saving {
                return;
            }
            form_saving.set(true);
            form_status.set(StatusKind::Info("Saving link...".to_string()));
            let form_saving = form_saving.clone();
            let form_status = form_status.clone();
            spawn_local(async move {
                match save_google_form_url(&trimmed).await {
                    Ok(()) => {
                        save_cached_form_url(&trimmed);
                        form_status.set(StatusKind::Success(
                            "Google Form link updated for all technicians.".to_string(),
                        ));
                    }
                    Err(err) => {
                        form_status.set(StatusKind::Error(err));
                    }
                }
                form_saving.set(false);
            });
        })
    };

    let load_requests = {
        let pending_requests = pending_requests.clone();
        let req_loading = req_loading.clone();
        let req_error = req_error.clone();
        Callback::from(move |_| {
            let pending_requests = pending_requests.clone();
            let req_loading = req_loading.clone();
            let req_error = req_error.clone();
            req_loading.set(true);
            spawn_local(async move {
                match fetch_pending_requests().await {
                    Ok(list) => {
                        pending_requests.set(list);
                        req_error.set(None);
                    }
                    Err(err) => {
                        req_error.set(Some(err));
                    }
                }
                req_loading.set(false);
            });
        })
    };

    // Load pending re-download requests when upload page opens
    {
        let load_requests = load_requests.clone();
        use_effect_with((), move |_| {
            load_requests.emit(());
            || ()
        });
    }

    let process_file = {
        let parsed_rows = parsed_rows.clone();
        let selected_file_name = selected_file_name.clone();
        let status = status.clone();
        let progress_pct = progress_pct.clone();
        let progress_text = progress_text.clone();
        Callback::from(move |file: GlooFile| {
            let name = file.name();
            selected_file_name.set(Some(name.clone()));
            parsed_rows.set(Vec::new());
            progress_pct.set(0);
            progress_text.set(String::new());
            status.set(StatusKind::Info(format!("Parsing '{name}'...")));

            let parsed_rows = parsed_rows.clone();
            let status = status.clone();
            spawn_local(async move {
                match read_as_bytes(&file).await {
                    Ok(bytes) => match parse_file_bytes(&name, &bytes) {
                        Ok(rows) => {
                            let count = rows.len();
                            parsed_rows.set(rows);
                            if count == 0 {
                                status.set(StatusKind::Error(
                                    "File parsed, but no data rows were found.".to_string(),
                                ));
                            } else {
                                status.set(StatusKind::Info(format!(
                                    "Ready to publish {count} row(s) from '{name}'."
                                )));
                            }
                        }
                        Err(err) => {
                            status.set(StatusKind::Error(err));
                        }
                    },
                    Err(err) => {
                        status.set(StatusKind::Error(format!("Failed to read file bytes: {err:?}")));
                    }
                }
            });
        })
    };

    let on_file_change = {
        let process_file = process_file.clone();
        Callback::from(move |e: Event| {
            if let Some(input) = e.target_dyn_into::<HtmlInputElement>() {
                if let Some(files) = input.files() {
                    if let Some(file) = files.get(0) {
                        process_file.emit(GlooFile::from(file));
                    }
                }
            }
        })
    };

    let on_drag_over = {
        let is_dragging = is_dragging.clone();
        Callback::from(move |e: DragEvent| {
            e.prevent_default();
            is_dragging.set(true);
        })
    };

    let on_drag_leave = {
        let is_dragging = is_dragging.clone();
        Callback::from(move |e: DragEvent| {
            e.prevent_default();
            is_dragging.set(false);
        })
    };

    let on_drop = {
        let is_dragging = is_dragging.clone();
        let process_file = process_file.clone();
        Callback::from(move |e: DragEvent| {
            e.prevent_default();
            is_dragging.set(false);
            if let Some(dt) = e.data_transfer() {
                if let Some(files) = dt.files() {
                    if let Some(file) = files.get(0) {
                        process_file.emit(GlooFile::from(file));
                    }
                }
            }
        })
    };

    let on_publish = {
        let parsed_rows = parsed_rows.clone();
        let is_publishing = is_publishing.clone();
        let progress_pct = progress_pct.clone();
        let progress_text = progress_text.clone();
        let status = status.clone();
        Callback::from(move |_| {
            let rows = (*parsed_rows).clone();
            if rows.is_empty() || *is_publishing {
                return;
            }
            is_publishing.set(true);
            progress_pct.set(5);
            progress_text.set("Clearing existing records...".to_string());
            status.set(StatusKind::Info("Publishing in progress...".to_string()));

            let is_publishing = is_publishing.clone();
            let progress_pct = progress_pct.clone();
            let progress_text = progress_text.clone();
            let status = status.clone();
            spawn_local(async move {
                if let Err(err) = delete_all_consumers().await {
                    status.set(StatusKind::Error(err));
                    progress_text.set("Aborted during delete step.".to_string());
                    is_publishing.set(false);
                    return;
                }

                let total = rows.len();
                let mut uploaded = 0usize;

                for chunk in rows.chunks(UPLOAD_CHUNK_SIZE) {
                    let next_count = uploaded + chunk.len();
                    progress_text.set(format!("Uploading rows {}–{} of {}...", uploaded + 1, next_count, total));

                    if let Err(err) = insert_consumers_chunk(chunk).await {
                        status.set(StatusKind::Error(format!(
                            "Upload failed after {uploaded}/{total} rows: {err}"
                        )));
                        is_publishing.set(false);
                        return;
                    }

                    uploaded = next_count;
                    let pct = 5 + ((uploaded as f64 / total as f64) * 95.0) as u32;
                    progress_pct.set(pct.min(100));
                }

                progress_pct.set(100);
                progress_text.set(format!("Done! {total} rows published."));
                status.set(StatusKind::Success(format!(
                    "Successfully replaced table and published {total} consumer record(s)."
                )));
                is_publishing.set(false);
            });
        })
    };

    let on_theme_click = {
        let cb = props.on_toggle_theme.clone();
        Callback::from(move |_| cb.emit(()))
    };

    let valid_coord_count = parsed_rows
        .iter()
        .filter(|r| valid_coords(r.mi_lat, r.mi_long).is_some())
        .count();

    let subdiv_count = parsed_rows
        .iter()
        .map(|r| sub_division_key(&r.sub_division))
        .filter(|k| !k.is_empty())
        .collect::<BTreeSet<_>>()
        .len();

    let dropzone_class = if *is_dragging {
        "dropzone dragging"
    } else {
        "dropzone"
    };

    html! {
        <div class="container">
            <header>
                <h1>{ "Daily Excel Upload" }</h1>
                <div class="controls">
                    <a href="#/" class="view-btn">{ "← Back to Dashboard" }</a>
                    <button
                        class="theme-toggle-btn"
                        onclick={on_theme_click}
                        title={if props.is_dark { "Switch to Light Theme" } else { "Switch to Dark Theme" }}
                    >
                        { "🌓" }
                    </button>
                </div>
            </header>

            <div class="upload-panel">
                <div
                    class={dropzone_class}
                    ondragover={on_drag_over}
                    ondragleave={on_drag_leave}
                    ondrop={on_drop}
                >
                    <input
                        type="file"
                        class="file-input-hidden"
                        accept=".xlsx,.xls,.csv"
                        onchange={on_file_change}
                        disabled={*is_publishing}
                    />
                    <div class="dropzone-icon">{ "📊" }</div>
                    <p class="dropzone-title">
                        {
                            if let Some(name) = (*selected_file_name).as_ref() {
                                format!("Selected: {name}")
                            } else {
                                "Drag & drop your .xlsx, .xls, or .csv file here".to_string()
                            }
                        }
                    </p>
                    <p class="dropzone-sub">
                        { "or click to browse • Columns: Meter No, Consumer No, Consumer Name, Consumer Address, Sub-Division, Mobile No, MI LAT, MI LONG" }
                    </p>
                </div>

                {
                    if !parsed_rows.is_empty() {
                        html! {
                            <>
                                <div class="kpi-container">
                                    <div class="kpi-card">
                                        <span class="kpi-title">{ "📋 Rows Ready" }</span>
                                        <span class="kpi-value">{ parsed_rows.len() }</span>
                                    </div>
                                    <div class="kpi-card">
                                        <span class="kpi-title">{ "📍 Valid Coords" }</span>
                                        <span class="kpi-value">{ valid_coord_count }</span>
                                    </div>
                                    <div class="kpi-card">
                                        <span class="kpi-title">{ "📁 Sub-Divisions" }</span>
                                        <span class="kpi-value">{ subdiv_count }</span>
                                    </div>
                                </div>

                                <div class="upload-actions">
                                    <button
                                        class="publish-btn"
                                        onclick={on_publish}
                                        disabled={*is_publishing}
                                    >
                                        {
                                            if *is_publishing {
                                                "Publishing...".to_string()
                                            } else {
                                                format!("Replace & Publish ({} rows)", parsed_rows.len())
                                            }
                                        }
                                    </button>
                                </div>
                            </>
                        }
                    } else {
                        html! {}
                    }
                }

                {
                    if *is_publishing || *progress_pct > 0 {
                        html! {
                            <div class="progress-wrapper">
                                <div class="progress-track">
                                    <div
                                        class="progress-fill"
                                        style={format!("width: {}%;", *progress_pct)}
                                    />
                                </div>
                                <span class="progress-label">
                                    { format!("{}% — {}", *progress_pct, *progress_text) }
                                </span>
                            </div>
                        }
                    } else {
                        html! {}
                    }
                }

                {
                    match &*status {
                        StatusKind::Idle => html! {},
                        StatusKind::Info(msg) => html! {
                            <div class="status-card">{ msg }</div>
                        },
                        StatusKind::Success(msg) => html! {
                            <div class="status-card success">{ format!("✅ {msg}") }</div>
                        },
                        StatusKind::Error(msg) => html! {
                            <div class="status-card error">{ format!("❌ {msg}") }</div>
                        },
                    }
                }

                {
                    if !parsed_rows.is_empty() {
                        html! {
                            <div class="preview-table-wrap">
                                <table class="preview-table">
                                    <thead>
                                        <tr>
                                            <th>{ "#" }</th>
                                            <th>{ "Meter No" }</th>
                                            <th>{ "Consumer No" }</th>
                                            <th>{ "Consumer Name" }</th>
                                            <th>{ "Sub-Division" }</th>
                                            <th>{ "Mobile No" }</th>
                                            <th>{ "Lat" }</th>
                                            <th>{ "Long" }</th>
                                            <th>{ "Address" }</th>
                                        </tr>
                                    </thead>
                                    <tbody>
                                        { for parsed_rows.iter().take(10).enumerate().map(|(i, r)| {
                                            html! {
                                                <tr key={i}>
                                                    <td>{ i + 1 }</td>
                                                    <td>{ &r.meter_no }</td>
                                                    <td>{ &r.consumer_no }</td>
                                                    <td>{ &r.consumer_name }</td>
                                                    <td>{ &r.sub_division }</td>
                                                    <td>{ &r.mobile_no }</td>
                                                    <td>{ r.mi_lat.map(|v| v.to_string()).unwrap_or_default() }</td>
                                                    <td>{ r.mi_long.map(|v| v.to_string()).unwrap_or_default() }</td>
                                                    <td>{ &r.consumer_address }</td>
                                                </tr>
                                            }
                                        }) }
                                    </tbody>
                                </table>
                            </div>
                        }
                    } else {
                        html! {}
                    }
                }
            </div>

            <div class="upload-panel" style="margin-top: 24px;">
                <div class="requests-header">
                    <h2 class="requests-title">{ "📝 Google Form Link" }</h2>
                </div>
                <p class="dropzone-sub">
                    { "Paste the full docs.google.com/forms/.../viewform link so it stays embedded inside the app." }
                </p>
                <form class="form-link-row" onsubmit={on_save_form_url}>
                    <input
                        type="url"
                        class="search-bar form-link-input"
                        placeholder="https://forms.gle/..."
                        value={(*form_url_input).clone()}
                        oninput={on_form_url_input}
                        disabled={*form_saving}
                        required=true
                    />
                    <button type="submit" class="publish-btn" disabled={*form_saving}>
                        { if *form_saving { "Saving..." } else { "💾 Save Link" } }
                    </button>
                </form>
                {
                    match &*form_status {
                        StatusKind::Idle => html! {},
                        StatusKind::Info(msg) => html! { <div class="status-card">{ msg }</div> },
                        StatusKind::Success(msg) => html! { <div class="status-card success">{ format!("✅ {msg}") }</div> },
                        StatusKind::Error(msg) => html! { <div class="status-card error">{ format!("❌ {msg}") }</div> },
                    }
                }
            </div>

            <div class="upload-panel" style="margin-top: 24px;">
                <div class="requests-header">
                    <h2 class="requests-title">
                        { format!("🔔 Re-download Requests ({})", pending_requests.len()) }
                    </h2>
                    <button
                        type="button"
                        class="refresh-btn"
                        onclick={Callback::from(move |_| load_requests.emit(()))}
                        disabled={*req_loading}
                    >
                        { if *req_loading { "⏳ Loading..." } else { "↻ Refresh" } }
                    </button>
                </div>

                {
                    if let Some(err) = (*req_error).as_ref() {
                        html! { <div class="status-card error">{ format!("❌ {err}") }</div> }
                    } else if pending_requests.is_empty() {
                        html! { <div class="status-card">{ "No pending re-download requests." }</div> }
                    } else {
                        html! {
                            <div class="requests-list">
                                { for pending_requests.iter().map(|req| {
                                    let req_id = req.id;
                                    let label = req.device_label.clone().unwrap_or_default();
                                    let requested_at = req.requested_at.clone().unwrap_or_default();

                                    let on_approve = {
                                        let pending_requests = pending_requests.clone();
                                        let req_error = req_error.clone();
                                        Callback::from(move |_| {
                                            let pending_requests = pending_requests.clone();
                                            let req_error = req_error.clone();
                                            spawn_local(async move {
                                                match update_request_status(req_id, "approved").await {
                                                    Ok(()) => {
                                                        let updated: Vec<_> = pending_requests
                                                            .iter()
                                                            .filter(|r| r.id != req_id)
                                                            .cloned()
                                                            .collect();
                                                        pending_requests.set(updated);
                                                    }
                                                    Err(err) => req_error.set(Some(err)),
                                                }
                                            });
                                        })
                                    };

                                    let on_reject = {
                                        let pending_requests = pending_requests.clone();
                                        let req_error = req_error.clone();
                                        Callback::from(move |_| {
                                            let pending_requests = pending_requests.clone();
                                            let req_error = req_error.clone();
                                            spawn_local(async move {
                                                match update_request_status(req_id, "rejected").await {
                                                    Ok(()) => {
                                                        let updated: Vec<_> = pending_requests
                                                            .iter()
                                                            .filter(|r| r.id != req_id)
                                                            .cloned()
                                                            .collect();
                                                        pending_requests.set(updated);
                                                    }
                                                    Err(err) => req_error.set(Some(err)),
                                                }
                                            });
                                        })
                                    };

                                    html! {
                                        <div key={req_id} class="request-row">
                                            <div class="request-meta">
                                                <span class="request-device">
                                                    {
                                                        if label.is_empty() {
                                                            format!("📱 {}", req.device_id)
                                                        } else {
                                                            format!("👤 {label} ({})", req.device_id)
                                                        }
                                                    }
                                                </span>
                                                <span class="request-sub">{ requested_at }</span>
                                            </div>
                                            <div class="request-actions">
                                                <button type="button" class="btn-approve" onclick={on_approve}>
                                                    { "✅ Approve" }
                                                </button>
                                                <button type="button" class="btn-reject" onclick={on_reject}>
                                                    { "❌ Reject" }
                                                </button>
                                            </div>
                                        </div>
                                    }
                                }) }
                            </div>
                        }
                    }
                }
            </div>
        </div>
    }
}
