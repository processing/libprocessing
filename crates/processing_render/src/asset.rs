//! Where a sketch's files are read from.

use std::path::PathBuf;

use bevy::asset::{AssetPath, io::AssetSourceId};
use processing_core::config::{Config, ConfigKey};

/// The asset source rooted at the sketch's folder.
pub const ASSETS_DIRECTORY: &str = "assets_directory";

/// A URL keeps its own source; a file is read from the asset root when one is configured.
pub fn asset_path(config: &Config, path: &str) -> AssetPath<'static> {
    if path.contains("://") {
        // a URL's fragment is not part of the request, and would read as an asset label
        let path = path.split_once('#').map_or(path, |(url, _)| url);
        return AssetPath::parse(path).into_owned();
    }
    let path = AssetPath::from_path_buf(PathBuf::from(path));
    match config.get(ConfigKey::AssetRootPath) {
        Some(_) => path.with_source(AssetSourceId::from(ASSETS_DIRECTORY)),
        None => path,
    }
}
