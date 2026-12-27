use omena_query::OmenaQueryTargetTransformOptionsV0;

use std::path::PathBuf;

use crate::{
    build::{BuildFileOptions, build_file, list_passes},
    bundle::{BundleCommandOptions, bundle_command},
    ci::ci_command,
    commands::{Cli, Command, ReportCommand},
    diagnostics::{dynamic_classname_diagnostics, source_diagnostics, style_diagnostics},
    explain::explain_command,
    external_sif_authority::CliExternalSifSelectionV0,
    facts::facts_file,
    format::format_sources,
    intel::intel_workspace,
    lint::lint_workspace,
    lock::lock_command,
    migrate::migrate_command,
    minify::minify_source,
    modules::modules_command,
    perceptual::perceptual_check,
    product_verb::{CliExit, ProductVerb},
    provenance::provenance_command,
    query::{
        cascade_at_position, context_from_engine_input, context_index, expression_flow,
        selector_projection, style_completion, style_hover_candidates,
    },
    reports::{report_resolution_policy, report_sass_module_conformance, report_soundiness},
    sass::sass_command,
    sdk::sdk_request,
    sif::sif_command,
    verification::verify_command,
};

/// Opaque proof that external-SIF paths came from the parsed CLI command.
///
/// The fields and minting constructor are private to this dispatch module, so
/// product consumers cannot manufacture a lock-bearing selection from an
/// arbitrary path. They can only consume a token minted while dispatching the
/// corresponding parsed command.
#[derive(Debug)]
pub(crate) struct ParsedCliExternalSifArgumentsV0 {
    explicit_sif_paths: Vec<PathBuf>,
    explicit_lockfile: Option<PathBuf>,
}

impl ParsedCliExternalSifArgumentsV0 {
    fn mint(explicit_sif_paths: Vec<PathBuf>, explicit_lockfile: Option<PathBuf>) -> Self {
        Self {
            explicit_sif_paths,
            explicit_lockfile,
        }
    }

    pub(crate) fn into_parts(self) -> (Vec<PathBuf>, Option<PathBuf>) {
        (self.explicit_sif_paths, self.explicit_lockfile)
    }
}

fn external_sif_selection_from_parsed_arguments(
    explicit_sif_paths: Vec<PathBuf>,
    explicit_lockfile: Option<PathBuf>,
) -> CliExternalSifSelectionV0 {
    CliExternalSifSelectionV0::from_parsed_cli_arguments(ParsedCliExternalSifArgumentsV0::mint(
        explicit_sif_paths,
        explicit_lockfile,
    ))
}

#[cfg(feature = "mdl")]
use crate::mdl::compress_file;

#[cfg(feature = "zk-audit")]
use crate::audit::audit_command;

#[cfg(test)]
pub(crate) fn run(cli: Cli) -> Result<(), String> {
    run_with_exit(cli).map_err(|error| error.to_string())
}

pub(crate) fn run_with_exit(cli: Cli) -> Result<(), CliExit> {
    let result = match cli.command {
        Command::Check {
            path: Some(path),
            target_query: Some(query),
            json,
            ..
        } => crate::facts::check_target_file(path, &query, json),
        Command::Check {
            path,
            write,
            json,
            target_query: _,
            watch: true,
        } => return crate::daemon::watch_check(path, write, json).map_err(CliExit::failure),
        Command::Check {
            path,
            write,
            json,
            target_query: _,
            watch: false,
        } => {
            return run_reserved_facts_alias(path, write, json);
        }
        Command::Facts { path, json } => facts_file(path, json),
        Command::Lint {
            root,
            profile,
            stylelint_config,
            write,
            json,
            watch: true,
        } => {
            return crate::daemon::watch_lint(root, profile, stylelint_config, write, json)
                .map_err(CliExit::failure);
        }
        Command::Lint {
            root,
            profile,
            stylelint_config,
            write,
            json,
            watch: false,
        } => lint_workspace(root, profile, stylelint_config, write, json),
        Command::Fmt {
            path,
            mode,
            check,
            json,
            watch: true,
        } => {
            return crate::daemon::watch_format(path, mode, check, json).map_err(CliExit::failure);
        }
        Command::Fmt {
            path,
            mode,
            check,
            json,
            watch: false,
        } => format_sources(path, mode, check, json),
        Command::Minify {
            input,
            profile,
            backend,
            target_query,
            context_json,
            engine_input_json,
            output,
            json,
        } => minify_source(
            input,
            profile,
            backend,
            target_query,
            context_json,
            engine_input_json,
            output,
            json,
        ),
        Command::Bundle {
            entry,
            css_out,
            evidence,
            source_paths,
            package_manifest_paths,
            sif_paths,
            lockfile,
        } => bundle_command(BundleCommandOptions {
            entry,
            css_out,
            evidence_path: evidence,
            source_paths,
            package_manifest_paths,
            external_sif_selection: external_sif_selection_from_parsed_arguments(
                sif_paths, lockfile,
            ),
        }),
        Command::Modules { command } => modules_command(command),
        Command::Sass { command } => sass_command(command),
        Command::Intel { root, json } => intel_workspace(root, json),
        Command::Migrate { command } => migrate_command(command),
        Command::Verify {
            root,
            engine_self,
            json,
        } => verify_command(root, engine_self, json),
        Command::Ci { root, json } => ci_command(root, json),
        Command::Sdk { request_json } => sdk_request(request_json),
        Command::Explain {
            command,
            watch: true,
        } => return crate::daemon::watch_explain(command).map_err(CliExit::failure),
        Command::Explain {
            command,
            watch: false,
        } => explain_command(command),
        Command::Build {
            path,
            output,
            passes,
            minify,
            strict_verification,
            target_query,
            allow_logical_to_physical,
            allow_scope_flatten,
            allow_layer_flatten,
            enable_supports_static_eval,
            enable_media_static_eval,
            drop_dark_mode_media_queries,
            context_json,
            engine_input_json,
            closed_style_world,
            tree_shake,
            bundle,
            legacy_emission,
            split_out_dir,
            bundle_entry_paths,
            source_paths,
            package_manifest_paths,
            source_map,
            input_source_maps,
            json,
        } => build_file(BuildFileOptions {
            path,
            output,
            pass_ids: passes,
            minify,
            strict_verification,
            postcss_compat: None,
            target_query,
            context_json,
            engine_input_json,
            closed_style_world,
            tree_shake,
            bundle,
            legacy_emission,
            split_out_dir,
            bundle_entry_paths,
            source_paths,
            package_manifest_paths,
            source_map,
            input_source_maps,
            target_options: OmenaQueryTargetTransformOptionsV0 {
                allow_logical_to_physical,
                allow_scope_flatten,
                allow_layer_flatten,
                enable_supports_static_eval,
                enable_media_static_eval,
                enable_container_static_eval: false,
                drop_dark_mode_media_queries,
            },
            json,
        }),
        Command::Passes { json } => list_passes(json),
        #[cfg(feature = "mdl")]
        Command::Compress {
            path,
            budget_bits,
            json,
        } => compress_file(path, budget_bits, json),
        Command::Context {
            path,
            engine_input_json,
            closed_style_world,
            json,
        } => context_from_engine_input(path, engine_input_json, closed_style_world, json),
        Command::ExpressionFlow {
            engine_input_json,
            json,
        } => expression_flow(engine_input_json, json),
        Command::SelectorProjection {
            engine_input_json,
            json,
        } => selector_projection(engine_input_json, json),
        Command::Cascade {
            path,
            line,
            character,
            engine_input_json,
            categorical_evidence,
            json,
        } => cascade_at_position(
            path,
            line,
            character,
            engine_input_json,
            categorical_evidence,
            json,
        ),
        Command::ContextIndex {
            path,
            engine_input_json,
            json,
        } => context_index(path, engine_input_json, json),
        Command::StyleDiagnostics {
            path,
            workspace_root,
            source_paths,
            source_document_paths,
            package_manifest_paths,
            sif_paths,
            lockfile,
            external,
            deep_analysis,
            stdin,
            json,
        } => style_diagnostics(
            path,
            workspace_root,
            source_paths,
            source_document_paths,
            package_manifest_paths,
            external_sif_selection_from_parsed_arguments(sif_paths, lockfile),
            external,
            deep_analysis,
            stdin,
            json,
        ),
        Command::StyleHoverCandidates { path, json } => style_hover_candidates(path, json),
        Command::StyleCompletion {
            path,
            line,
            character,
            json,
        } => style_completion(path, line, character, json),
        Command::SourceDiagnostics {
            source_uri,
            candidates_json,
            source_path,
            source_paths,
            package_manifest_paths,
            json,
        } => source_diagnostics(
            source_uri,
            candidates_json,
            source_path,
            source_paths,
            package_manifest_paths,
            json,
        ),
        Command::DynamicClassnameDiagnostics { input_json, json } => {
            dynamic_classname_diagnostics(input_json, json)
        }
        Command::PerceptualCheck { path, json } => perceptual_check(path, json),
        Command::Lock {
            lockfile,
            json,
            command,
        } => lock_command(lockfile, json, command),
        Command::Sif { command } => sif_command(command),
        Command::Provenance { command } => provenance_command(command),
        Command::Report { command } => match command {
            ReportCommand::Soundiness {
                source_paths,
                source_document_paths,
                package_manifest_paths,
                sif_paths,
                lockfile,
                external,
                no_suppress,
                max_suppressions,
                report_stale_suppressions,
                json,
            } => report_soundiness(
                source_paths,
                source_document_paths,
                package_manifest_paths,
                external_sif_selection_from_parsed_arguments(sif_paths, lockfile),
                external,
                no_suppress,
                max_suppressions,
                report_stale_suppressions,
                json,
            ),
            ReportCommand::ResolutionPolicy { json } => report_resolution_policy(json),
            ReportCommand::SassModuleConformance { json } => report_sass_module_conformance(json),
        },
        #[cfg(feature = "zk-audit")]
        Command::Audit { command } => audit_command(command),
    };
    result.map_err(CliExit::failure)
}

fn run_reserved_facts_alias(
    path: Option<std::path::PathBuf>,
    write: bool,
    json: bool,
) -> Result<(), CliExit> {
    let Some(path) = path else {
        return Err(CliExit::not_yet_wired(ProductVerb::Check));
    };
    if write {
        return Err(CliExit::not_yet_wired(ProductVerb::Check));
    }
    eprintln!("warning: `omena check <file>` is deprecated; use `omena facts <file>`");
    facts_file(path, json).map_err(CliExit::failure)
}
