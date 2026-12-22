//! The TypeScript project that answered a lookup owns mapper precedence.
//! Report its configuration/program diagnostics without running a second type
//! checker, promoting a missing mapper to a key, or dropping unrelated facts.
use super::reads::ProjectReads;
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeSet;
use tsrs_api::Session;

#[derive(Debug, Clone, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MapperIssue {
    pub source: &'static str,
    pub reason: &'static str,
    pub code: Option<u32>,
    pub path: String,
    pub start: Option<u32>,
    pub end: Option<u32>,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub extension: Option<String>,
}

impl MapperIssue {
    pub(super) fn local(path: &str, reason: &'static str, message: &str) -> Self {
        Self {
            source: "omena",
            extension: None,
            path: path.to_owned(),
            reason,
            message: message.to_owned(),
            code: None,
            start: None,
            end: None,
        }
    }
}

#[derive(Debug, Default)]
pub(super) struct ProjectIssues {
    pub refused: BTreeSet<MapperIssue>,
    pub diagnostics: BTreeSet<MapperIssue>,
    pub conflicted_configs: BTreeSet<String>,
    pub blocked_configs: BTreeSet<String>,
    visited: BTreeSet<u64>,
}

impl ProjectIssues {
    pub fn begin(&mut self) {
        self.diagnostics.clear();
        self.conflicted_configs.clear();
        self.visited.clear();
    }
}

fn as_u32(value: &Value) -> Option<u32> {
    value.as_u64().and_then(|n| u32::try_from(n).ok())
}

pub(super) fn capture(session: &Session, reads: &ProjectReads, params: &Value, project: &Value) {
    // A null default project is already reported as a project miss.
    let Some(handle) = project["handle"].as_u64() else {
        return;
    };
    if !reads
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .issues
        .visited
        .insert(handle)
    {
        return;
    }
    let config = project["configFileName"].as_str().unwrap_or_default();
    let mut issues = BTreeSet::new();
    let mut conflict = false;
    // Read the program pinned by the actual request. Arguments to compiler
    // diagnostics are structured and do not depend on the host locale.
    if let Some(snapshot) = params["snapshot"]
        .as_u64()
        .and_then(|id| session.snapshot_data(id).ok())
        && let Ok(program) = snapshot.get_program(tsrs_project::Handle(handle))
    {
        for (method, diagnostics) in [
            (
                "getConfigFileParsingDiagnostics",
                program.get_config_file_parsing_diagnostics(),
            ),
            ("getProgramDiagnostics", program.get_program_diagnostics()),
        ] {
            for item in diagnostics {
                let code = item.code();
                let reason = match code {
                    18067 | 18126..=18128 => "conflictingMappers",
                    18068 | 18124 => "mapperNotAllowed",
                    18075 => "missingMapperPackage",
                    18065..=18110 | 18118..=18128 | 18130..=18141 => "mapperDiagnostic",
                    _ => continue,
                };
                let extension = match code {
                    18067 => item.message_args().first(),
                    18126..=18128 => item.message_args().get(1),
                    _ => None,
                }
                .cloned();
                if reason == "conflictingMappers"
                    && extension
                        .as_deref()
                        .is_none_or(|ext| ".module.css".ends_with(&ext.to_ascii_lowercase()))
                {
                    conflict = true;
                }
                // Reuse tsrs' original-file and UTF-16 conversion. Only
                // serialize relevant diagnostics, never a whole program.
                let wire = tsrs_api::diagnostics::diagnostic_responses(&[item]);
                let diagnostic = tsrs_core::json::marshal(&wire)
                    .ok()
                    .and_then(|s| serde_json::from_str::<Vec<Value>>(&s).ok())
                    .and_then(|mut fields| fields.pop())
                    .unwrap_or(Value::Null);
                issues.insert(MapperIssue {
                    source: method,
                    reason,
                    code: u32::try_from(code).ok(),
                    extension,
                    path: diagnostic["fileName"].as_str().unwrap_or(config).to_owned(),
                    start: as_u32(&diagnostic["pos"]),
                    end: as_u32(&diagnostic["end"]),
                    message: item.localize(),
                });
            }
        }
    } else {
        issues.insert(MapperIssue::local(
            config,
            "diagnosticsUnavailable",
            "Cannot read the active mapper configuration.",
        ));
        conflict = true;
    }
    let mut inputs = reads.lock().unwrap_or_else(|e| e.into_inner());
    if conflict {
        inputs.issues.conflicted_configs.insert(config.to_owned());
    }
    inputs.issues.diagnostics.extend(issues);
}
