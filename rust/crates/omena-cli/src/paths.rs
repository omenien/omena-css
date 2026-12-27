use std::path::{Path, PathBuf};

pub(crate) fn cli_path_to_file_uri(path: &Path) -> String {
    omena_query::file_uri::path_to_file_uri_from_normalized_path(path)
}

pub(crate) fn cli_file_uri_to_path(uri: &str) -> Option<PathBuf> {
    omena_query::file_uri::file_uri_to_path(uri)
}

pub(crate) fn path_string(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

pub(crate) fn style_resolution_workspace_uri_for_path(path: &Path) -> Option<String> {
    std::path::absolute(path)
        .ok()?
        .parent()
        .and_then(discover_style_resolution_workspace_root)
        .map(cli_path_to_file_uri)
}

pub(crate) fn discover_style_resolution_workspace_root(path: &Path) -> Option<&Path> {
    path.ancestors().find(|candidate| {
        [
            "tsconfig.json",
            "tsconfig.base.json",
            "jsconfig.json",
            "package.json",
            "vite.config.ts",
            "vite.config.js",
            "webpack.config.js",
        ]
        .iter()
        .chain(omena_query::config_chain::CONFIG_CANDIDATES)
        .any(|marker| candidate.join(marker).is_file())
    })
}
