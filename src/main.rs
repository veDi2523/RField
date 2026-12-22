mod api;
mod cache;
mod config;
mod dashboard;
mod form;
mod map;
mod models;
mod parser;
mod upload;

use wasm_bindgen::closure::Closure;
use wasm_bindgen::JsCast;
use yew::prelude::*;

use crate::dashboard::DashboardPage;
use crate::form::FormPage;
use crate::upload::UploadPage;

#[derive(Clone, PartialEq)]
enum Route {
    Dashboard,
    Form,
    Upload,
}

fn current_route() -> Route {
    let hash = web_sys::window()
        .and_then(|w| w.location().hash().ok())
        .unwrap_or_default();
    let trimmed = hash.trim_end_matches('/');
    if trimmed == "#/upload" {
        Route::Upload
    } else if trimmed == "#/form" {
        Route::Form
    } else {
        Route::Dashboard
    }
}

fn apply_theme(is_dark: bool) {
    if let Some(doc) = web_sys::window().and_then(|w| w.document()) {
        if let Some(root) = doc.document_element() {
            let _ = root.set_attribute("data-theme", if is_dark { "dark" } else { "light" });
        }
    }
    map::invalidate_size();
}

#[function_component(App)]
fn app() -> Html {
    let route = use_state(current_route);
    let is_dark = use_state(|| false);

    // Sync hash routing on hashchange event
    {
        let route = route.clone();
        use_effect_with((), move |_| {
            let window = web_sys::window().expect("no global `window` exists");
            let route_cb = route.clone();
            let closure = Closure::<dyn Fn()>::new(move || {
                route_cb.set(current_route());
            });
            let _ = window.add_event_listener_with_callback(
                "hashchange",
                closure.as_ref().unchecked_ref(),
            );
            move || {
                let _ = window.remove_event_listener_with_callback(
                    "hashchange",
                    closure.as_ref().unchecked_ref(),
                );
                drop(closure);
            }
        });
    }

    // Apply light/dark theme attribute on <html>
    {
        let dark_val = *is_dark;
        use_effect_with(dark_val, |&dark| {
            apply_theme(dark);
            || ()
        });
    }

    let on_toggle_theme = {
        let is_dark = is_dark.clone();
        Callback::from(move |_| {
            is_dark.set(!*is_dark);
        })
    };

    html! {
        <>
            <div class="bg-graphics">
                <div class="blob blob-1"></div>
                <div class="blob blob-2"></div>
            </div>
            {
                match *route {
                    Route::Dashboard => html! {
                        <DashboardPage is_dark={*is_dark} on_toggle_theme={on_toggle_theme} />
                    },
                    Route::Form => html! {
                        <FormPage is_dark={*is_dark} on_toggle_theme={on_toggle_theme} />
                    },
                    Route::Upload => html! {
                        <UploadPage is_dark={*is_dark} on_toggle_theme={on_toggle_theme} />
                    },
                }
            }
        </>
    }
}

fn main() {
    yew::Renderer::<App>::new().render();
}
