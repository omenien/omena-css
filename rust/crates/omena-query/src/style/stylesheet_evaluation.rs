use std::collections::{BTreeMap, BTreeSet};

pub(super) use omena_query_transform_runner::derive_static_stylesheet_module_evaluation;
use omena_scss_eval::{
    derive_static_scss_stylesheet_module_configurable_variable_names as derive_omena_scss_eval_static_scss_stylesheet_module_configurable_variable_names,
    derive_static_scss_stylesheet_module_variable_exports as derive_omena_scss_eval_static_scss_stylesheet_module_variable_exports,
};

pub(super) fn derive_static_scss_stylesheet_module_variable_exports(
    style_source: &str,
) -> BTreeMap<String, String> {
    derive_omena_scss_eval_static_scss_stylesheet_module_variable_exports(style_source)
}

pub(super) fn derive_static_scss_stylesheet_module_configurable_variable_names(
    style_source: &str,
) -> BTreeSet<String> {
    derive_omena_scss_eval_static_scss_stylesheet_module_configurable_variable_names(style_source)
}
