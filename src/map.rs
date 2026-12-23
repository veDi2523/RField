use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = ["window", "LeafletBridge"], js_name = initMap)]
    pub fn init_map(container_id: &str);

    #[wasm_bindgen(js_namespace = ["window", "LeafletBridge"], js_name = destroyMap)]
    pub fn destroy_map();

    #[wasm_bindgen(js_namespace = ["window", "LeafletBridge"], js_name = clearMarkers)]
    pub fn clear_markers();

    #[wasm_bindgen(js_namespace = ["window", "LeafletBridge"], js_name = addMarker)]
    pub fn add_marker(id: f64, lat: f64, lng: f64, meter_no: &str, consumer_name: &str);

    #[wasm_bindgen(js_namespace = ["window", "LeafletBridge"], js_name = fitBounds)]
    pub fn fit_bounds();

    #[wasm_bindgen(js_namespace = ["window", "LeafletBridge"], js_name = clearActiveMarker)]
    pub fn clear_active_marker();

    #[wasm_bindgen(js_namespace = ["window", "LeafletBridge"], js_name = focusMarker)]
    pub fn focus_marker(id: f64);

    #[wasm_bindgen(js_namespace = ["window", "LeafletBridge"], js_name = setOnMarkerClick)]
    pub fn set_on_marker_click(cb: &JsValue);

    #[wasm_bindgen(js_namespace = ["window", "LeafletBridge"], js_name = setOnToggleFullscreen)]
    pub fn set_on_toggle_fullscreen(cb: &JsValue);

    #[wasm_bindgen(js_namespace = ["window", "LeafletBridge"], js_name = setFullscreenState)]
    pub fn set_fullscreen_state(is_fullscreen: bool);

    #[wasm_bindgen(js_namespace = ["window", "LeafletBridge"], js_name = centerOnUser)]
    pub fn center_on_user() -> bool;

    #[wasm_bindgen(js_namespace = ["window", "LeafletBridge"], js_name = invalidateSize)]
    pub fn invalidate_size();
}
