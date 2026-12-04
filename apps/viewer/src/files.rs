//! Files in and out of the viewer: the file picker, dropped files and, natively, the paths given
//! at launch and the screenshots. The rest of the viewer never touches the file system.

use std::future::Future;

use flight_store::Source;

/// Asks the user for a log. `None` when the dialog was closed.
pub fn pick() -> impl Future<Output = Option<Source>> {
    let dialog = rfd::AsyncFileDialog::new()
        .set_title("Open a flight log")
        .add_filter("DJI flight record", &["txt"]);
    async move {
        let file = dialog.pick_file().await?;
        Some(Source {
            name: file.file_name(),
            bytes: file.read().await,
        })
    }
}

/// Reads a file dropped on the window
pub async fn dropped(file: egui::DroppedFileHandle) -> Result<Source, String> {
    let name = file
        .path()
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    #[cfg(not(target_arch = "wasm32"))]
    let bytes = file.bytes();
    #[cfg(target_arch = "wasm32")]
    let bytes = file.bytes_async().await;
    let bytes = bytes.map_err(|error| format!("could not read {name}: {error}"))?;
    Ok(Source { name, bytes })
}

/// Reads a log given by path at launch
#[cfg(not(target_arch = "wasm32"))]
pub async fn read(path: std::path::PathBuf) -> Result<Source, String> {
    #[expect(clippy::disallowed_methods, reason = "files are read here only")]
    let bytes = std::fs::read(&path)
        .map_err(|error| format!("could not read {}: {error}", path.display()))?;
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    Ok(Source { name, bytes })
}

/// Saves a screenshot as PNG
#[cfg(not(target_arch = "wasm32"))]
pub fn write_png(path: &std::path::Path, image: &egui::ColorImage) -> Result<(), String> {
    let fail =
        |error: &dyn std::fmt::Display| format!("could not write {}: {error}", path.display());
    #[expect(clippy::disallowed_types, reason = "files are written here only")]
    let file = std::fs::File::create(path).map_err(|e| fail(&e))?;
    let [width, height] = image.resolution();
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), width as u32, height as u32);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let pixels: Vec<u8> = image.pixels().iter().flat_map(|c| c.to_array()).collect();
    encoder
        .write_header()
        .and_then(|mut writer| writer.write_image_data(&pixels))
        .map_err(|e| fail(&e))
}
