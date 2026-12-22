use wasm_bindgen_futures::spawn_local;
use yew::prelude::*;

use crate::api::fetch_google_form_url;
use crate::cache::{get_cached_form_url, save_cached_form_url};

#[derive(Properties, PartialEq)]
pub struct FormProps {
    pub is_dark: bool,
    pub on_toggle_theme: Callback<()>,
}

/// Ensures Google Form `docs.google.com/forms/.../viewform` URLs include `embedded=true`
/// so they render seamlessly inside the app iframe.
fn to_embed_url(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.contains("docs.google.com/forms/") && !trimmed.contains("embedded=true") {
        let sep = if trimmed.contains('?') { '&' } else { '?' };
        format!("{trimmed}{sep}embedded=true")
    } else {
        trimmed.to_string()
    }
}

/// Strips `embedded=true` for the external browser fallback link.
fn to_external_url(raw: &str) -> String {
    let trimmed = raw.trim();
    trimmed
        .replace("?embedded=true&", "?")
        .replace("&embedded=true", "")
        .replace("?embedded=true", "")
}

#[function_component(FormPage)]
pub fn form_page(props: &FormProps) -> Html {
    let form_url = use_state(get_cached_form_url);
    let iframe_loaded = use_state(|| false);

    // Fetch latest Google Form URL from Supabase
    {
        let form_url = form_url.clone();
        use_effect_with((), move |_| {
            spawn_local(async move {
                if let Ok(Some(url)) = fetch_google_form_url().await {
                    save_cached_form_url(&url);
                    form_url.set(url);
                }
            });
            || ()
        });
    }

    let on_theme_click = {
        let cb = props.on_toggle_theme.clone();
        Callback::from(move |_| cb.emit(()))
    };

    let on_iframe_load = {
        let iframe_loaded = iframe_loaded.clone();
        Callback::from(move |_| {
            iframe_loaded.set(true);
        })
    };

    let embed_url = to_embed_url(&form_url);
    let external_url = to_external_url(&form_url);
    let is_short_link = form_url.contains("forms.gle/");

    html! {
        <div class="container form-page-container">
            <header class="form-page-header">
                <div class="header-title-row">
                    <h1>{ "📝 Field Visit Form" }</h1>
                </div>
                <div class="controls">
                    <a href="#/" class="view-btn">{ "← Back" }</a>
                    <a
                        href={external_url}
                        target="_blank"
                        rel="noopener noreferrer"
                        class="view-btn"
                        title="Open in external browser"
                    >
                        { "↗ Browser" }
                    </a>
                    <button
                        class="theme-toggle-btn"
                        onclick={on_theme_click}
                        title={if props.is_dark { "Switch to Light Theme" } else { "Switch to Dark Theme" }}
                    >
                        { "🌓" }
                    </button>
                </div>
            </header>

            {
                if is_short_link {
                    html! {
                        <div class="status-card" style="margin-bottom: 12px;">
                            { "Tip: Update the form link in Admin Panel using the full docs.google.com/forms/.../viewform URL for best in-app embedding." }
                        </div>
                    }
                } else {
                    html! {}
                }
            }

            <div class="form-frame-panel">
                {
                    if !*iframe_loaded {
                        html! {
                            <div class="form-loading-overlay">
                                { "Loading form..." }
                            </div>
                        }
                    } else {
                        html! {}
                    }
                }
                <iframe
                    src={embed_url}
                    class="form-iframe"
                    title="O&M Field Visit Form"
                    frameborder="0"
                    marginheight="0"
                    marginwidth="0"
                    onload={on_iframe_load}
                >
                    { "Loading..." }
                </iframe>
            </div>
        </div>
    }
}
