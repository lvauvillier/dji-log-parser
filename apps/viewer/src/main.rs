//! The flight log viewer, on the desktop and in the browser from the same code.

mod app;
mod files;
mod jobs;
mod key;
mod layouts;
mod panels;
mod settings;
mod shell;
mod theme;
mod ui;
mod units;

#[cfg(not(target_arch = "wasm32"))]
const TITLE: &str = "Flight log viewer";

#[cfg(not(target_arch = "wasm32"))]
fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(TITLE)
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([720.0, 480.0])
            .with_drag_and_drop(true),
        // A screenshot is taken at the first size, not at the size the user left
        persist_window: std::env::var_os("VIEWER_SCREENSHOT").is_none(),
        ..Default::default()
    };
    eframe::run_native(
        TITLE,
        options,
        Box::new(|cc| Ok(Box::new(app::ViewerApp::new(cc)))),
    )
}

/// Starts in the page's `<canvas id="viewer">`; the loading message is replaced by the error if
/// the app fails to start
#[cfg(target_arch = "wasm32")]
fn main() {
    use wasm_bindgen::JsCast;

    wasm_bindgen_futures::spawn_local(async {
        let Some(document) = web_sys::window().and_then(|window| window.document()) else {
            return;
        };
        let canvas = document
            .get_element_by_id("viewer")
            .and_then(|element| element.dyn_into::<web_sys::HtmlCanvasElement>().ok());
        let result = match canvas {
            Some(canvas) => {
                eframe::WebRunner::new()
                    .start(
                        canvas,
                        eframe::WebOptions::default(),
                        Box::new(|cc| Ok(Box::new(app::ViewerApp::new(cc)))),
                    )
                    .await
            }
            None => Err("no <canvas id=\"viewer\"> in the page".into()),
        };
        if let Some(loading) = document.get_element_by_id("loading") {
            match result {
                Ok(()) => loading.remove(),
                Err(error) => loading.set_text_content(Some(&format!(
                    "The viewer failed to start: {}",
                    error.as_string().unwrap_or_else(|| format!("{error:?}"))
                ))),
            }
        }
    });
}
