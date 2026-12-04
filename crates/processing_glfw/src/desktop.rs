//! What a sketch asks of the desktop around it: file dialogs and the web browser.

use std::path::{Path, PathBuf};

use processing_core::error::{ProcessingError, Result};

fn dialog(prompt: &str, folder: Option<&Path>) -> Option<rfd::FileDialog> {
    // a capture run has nobody to answer a dialog
    if processing_render::ci::enabled() {
        return None;
    }
    let dialog = rfd::FileDialog::new().set_title(prompt);
    Some(match folder {
        Some(folder) => dialog.set_directory(folder),
        None => dialog,
    })
}

/// Asks for an existing file, starting in `folder`; `None` when the dialog is cancelled.
pub fn select_input(prompt: &str, folder: Option<&Path>) -> Option<PathBuf> {
    dialog(prompt, folder)?.pick_file()
}

/// Asks where to save a file, offering `file_name`; `None` when the dialog is cancelled.
pub fn select_output(
    prompt: &str,
    folder: Option<&Path>,
    file_name: Option<&str>,
) -> Option<PathBuf> {
    let dialog = dialog(prompt, folder)?;
    match file_name {
        Some(file_name) => dialog.set_file_name(file_name),
        None => dialog,
    }
    .save_file()
}

/// Asks for a folder, starting in `folder`; `None` when the dialog is cancelled.
pub fn select_folder(prompt: &str, folder: Option<&Path>) -> Option<PathBuf> {
    dialog(prompt, folder)?.pick_folder()
}

/// Opens a web page in the default browser.
pub fn link(url: &str) -> Result<()> {
    // a capture run leaves the desktop alone
    if processing_render::ci::enabled() {
        return Ok(());
    }
    webbrowser::open(url)
        .map_err(|e| ProcessingError::InvalidArgument(format!("could not open {url:?}: {e}")))
}
