//! Process and protocol client for the TypeScript native-preview type-fact provider.

use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
    io::{self, Read, Write},
    process::{Child, Command, Stdio},
};

use base64::Engine as _;
use omena_evidence_graph::ValueDomainPrecisionV1;
use serde::{Deserialize, Serialize};

pub const TSGO_TYPE_FLAGS_UNION: u64 = 134_217_728;
pub const TSGO_TYPE_FLAGS_ANY: u64 = 1;
pub const TSGO_TYPE_FLAGS_UNDEFINED: u64 = 4;
pub const TSGO_TYPE_FLAGS_NULL: u64 = 8;
pub const TSGO_TYPE_FLAGS_STRING_LITERAL: u64 = 1_024;
pub const TSGO_TYPE_FLAGS_NUMBER_LITERAL: u64 = 2_048;
pub const TSGO_TYPE_FLAGS_ENUM_LITERAL: u64 = 32_768;
pub const TSGO_TYPE_FLAGS_NULLISH: u64 = TSGO_TYPE_FLAGS_UNDEFINED | TSGO_TYPE_FLAGS_NULL;
pub const TSGO_EXACT_DOMAIN_MEMBER_LIMIT_V0: usize = 256;
pub const TSGO_SPAN_TYPE_FACT_REASON_EXACT_FINITE_DOMAIN_V0: &str = "exactFiniteDomain";
pub const TSGO_SPAN_TYPE_FACT_REASON_PROJECT_MISS_V0: &str = "projectMiss";
pub const TSGO_SPAN_TYPE_FACT_REASON_SOURCE_FILE_MISS_V0: &str = "sourceFileMiss";
pub const TSGO_SPAN_TYPE_FACT_REASON_NODE_SPAN_MISMATCH_V0: &str = "nodeSpanMismatch";
pub const TSGO_SPAN_TYPE_FACT_REASON_NON_EXACT_DOMAIN_V0: &str = "nonExactDomain";
pub const TSGO_SPAN_TYPE_FACT_REASON_MISSING_UNION_IDENTITY_V0: &str = "missingUnionIdentity";
pub const TSGO_SPAN_TYPE_FACT_REASON_INVALID_UNION_MEMBERS_V0: &str = "invalidUnionMembers";
pub const TSGO_SPAN_TYPE_FACT_REASON_NON_EXACT_UNION_MEMBER_V0: &str = "nonExactUnionMember";
pub const TSGO_SPAN_TYPE_FACT_REASON_UNION_MEMBER_LIMIT_EXCEEDED_V0: &str =
    "unionMemberLimitExceeded";
pub const TSGO_SPAN_TYPE_FACT_REASON_VOCABULARY_V0: [&str; 9] = [
    TSGO_SPAN_TYPE_FACT_REASON_EXACT_FINITE_DOMAIN_V0,
    TSGO_SPAN_TYPE_FACT_REASON_PROJECT_MISS_V0,
    TSGO_SPAN_TYPE_FACT_REASON_SOURCE_FILE_MISS_V0,
    TSGO_SPAN_TYPE_FACT_REASON_NODE_SPAN_MISMATCH_V0,
    TSGO_SPAN_TYPE_FACT_REASON_NON_EXACT_DOMAIN_V0,
    TSGO_SPAN_TYPE_FACT_REASON_MISSING_UNION_IDENTITY_V0,
    TSGO_SPAN_TYPE_FACT_REASON_INVALID_UNION_MEMBERS_V0,
    TSGO_SPAN_TYPE_FACT_REASON_NON_EXACT_UNION_MEMBER_V0,
    TSGO_SPAN_TYPE_FACT_REASON_UNION_MEMBER_LIMIT_EXCEEDED_V0,
];
pub const TSGO_TYPE_ORACLE_PROVIDER_ID_V0: &str = "tsgo";
pub const TSGO_TYPE_ORACLE_PROVIDER_KIND_V0: &str = "type-oracle";
pub const TSGO_UNKNOWN_PRECISION_VALUE_DOMAIN_V0: &str = "unknown";
pub const TSGO_UNKNOWN_PRECISION_PROVENANCE_V0: &str =
    "tsgo-provider.unavailable->unknown-precision";

const HEADER_OFFSET_STRING_TABLE_OFFSETS: usize = 24;
const HEADER_OFFSET_STRING_TABLE: usize = 28;
const HEADER_OFFSET_EXTENDED_DATA: usize = 32;
const HEADER_OFFSET_NODES: usize = 40;
const HEADER_SIZE: usize = 64;
const NODE_LEN: usize = 28;
const NODE_OFFSET_KIND: usize = 0;
const NODE_OFFSET_POS: usize = 4;
const NODE_OFFSET_END: usize = 8;
const NODE_OFFSET_DATA: usize = 20;
const KIND_NODE_LIST: u32 = 4_294_967_295;
const NODE_EXTENDED_DATA_MASK: u32 = 16_777_215;
const SOURCE_FILE_EXTENDED_DATA_OFFSET_TEXT: usize = 0;
const SOURCE_FILE_EXTENDED_DATA_OFFSET_PATH: usize = 8;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaTsgoClientBoundarySummaryV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub client_name: &'static str,
    pub runtime_model: &'static str,
    pub workspace_process_policy: WorkspaceProcessPolicyV0,
    pub request_path_policy: Vec<&'static str>,
    pub api_methods: Vec<TsgoApiMethodV0>,
    pub type_fact_contract: TypeFactContractV0,
    pub provider_capabilities: ProviderCapabilitiesV0,
    pub lifecycle: TsgoClientLifecycleV0,
    pub recovery_policy: TsgoRecoveryPolicyV0,
    pub ready_surfaces: Vec<&'static str>,
    pub cme_coupled_surfaces: Vec<&'static str>,
    pub next_decoupling_targets: Vec<&'static str>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceProcessPolicyV0 {
    pub process_scope: &'static str,
    pub startup_mode: &'static str,
    pub shutdown_owner: &'static str,
    pub max_workspace_processes: usize,
    pub default_checker_workers: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TsgoApiMethodV0 {
    pub method: &'static str,
    pub phase: &'static str,
    pub purpose: &'static str,
    pub request_group: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TypeFactContractV0 {
    pub input_contract: &'static str,
    pub target_identity: Vec<&'static str>,
    pub output_contract: &'static str,
    pub unresolved_behavior: &'static str,
    pub project_miss_behavior: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderCapabilitiesV0 {
    pub provider_id: &'static str,
    pub provider_kind: &'static str,
    pub capability_surface: &'static str,
    pub input_contract: &'static str,
    pub output_contract: &'static str,
    pub fallback_discipline: ProviderUnresolvedDisciplineV0,
    pub unknown_precision_value_domain: ValueDomainPrecisionV1,
    pub downgrade_provenance: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ProviderUnresolvedDisciplineV0 {
    UnknownNotGuess,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TsgoClientLifecycleV0 {
    pub open_project_method: &'static str,
    pub snapshot_release_method: &'static str,
    pub cancellation_boundary: &'static str,
    pub stale_result_policy: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TsgoRecoveryPolicyV0 {
    pub retry_scope: &'static str,
    pub max_batch_attempts: usize,
    pub recoverable_errors: Vec<&'static str>,
    pub recovery_action: &'static str,
    pub snapshot_policy: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TsgoProviderRetryPolicyV0 {
    pub max_batch_attempts: usize,
}

pub trait TsgoCancellationTokenV0 {
    fn is_cancelled(&self) -> bool;
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TsgoNeverCancelledTokenV0;

impl TsgoCancellationTokenV0 for TsgoNeverCancelledTokenV0 {
    fn is_cancelled(&self) -> bool {
        false
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TsgoTypeFactRequestV0 {
    pub workspace_root: String,
    pub config_path: String,
    pub targets: Vec<TsgoTypeFactTargetV0>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TsgoTypeFactTargetV0 {
    pub file_path: String,
    pub expression_id: String,
    pub position: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[non_exhaustive]
#[serde(rename_all = "camelCase")]
pub struct TsgoSpanTypeFactRequestV0 {
    pub workspace_root: String,
    pub config_path: String,
    pub targets: Vec<TsgoSpanTypeFactTargetV0>,
}

impl TsgoSpanTypeFactRequestV0 {
    pub fn new(
        workspace_root: String,
        config_path: String,
        targets: Vec<TsgoSpanTypeFactTargetV0>,
    ) -> Self {
        Self {
            workspace_root,
            config_path,
            targets,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[non_exhaustive]
#[serde(rename_all = "camelCase")]
pub struct TsgoSpanTypeFactTargetV0 {
    pub file_path: String,
    pub expression_id: String,
    pub start_position: u32,
    pub end_position: u32,
}

impl TsgoSpanTypeFactTargetV0 {
    pub fn new(
        file_path: String,
        expression_id: String,
        start_position: u32,
        end_position: u32,
    ) -> Self {
        Self {
            file_path,
            expression_id,
            start_position,
            end_position,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TsgoTypeFactResultEntryV0 {
    pub file_path: String,
    pub expression_id: String,
    pub resolved_type: TsgoResolvedTypeV0,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[non_exhaustive]
#[serde(rename_all = "camelCase")]
pub struct TsgoSpanTypeFactResultEntryV0 {
    pub file_path: String,
    pub expression_id: String,
    pub outcome: &'static str,
    pub reason: &'static str,
    pub span_exact: bool,
    pub non_nullish_member_count: usize,
    pub resolved_member_count: usize,
    pub resolved_type: TsgoResolvedTypeV0,
}

impl TsgoSpanTypeFactResultEntryV0 {
    pub fn resolved(
        file_path: String,
        expression_id: String,
        reason: &'static str,
        member_count: usize,
        resolved_type: TsgoResolvedTypeV0,
    ) -> Self {
        Self {
            file_path,
            expression_id,
            outcome: "resolved",
            reason,
            span_exact: true,
            non_nullish_member_count: member_count,
            resolved_member_count: member_count,
            resolved_type,
        }
    }

    pub fn refused(
        file_path: String,
        expression_id: String,
        reason: &'static str,
        span_exact: bool,
        non_nullish_member_count: usize,
        resolved_member_count: usize,
    ) -> Self {
        Self {
            file_path,
            expression_id,
            outcome: "refused",
            reason,
            span_exact,
            non_nullish_member_count,
            resolved_member_count,
            resolved_type: unresolvable_tsgo_type(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[non_exhaustive]
#[serde(rename_all = "camelCase")]
pub struct TsgoTypeFactCollectionResultV0 {
    pub type_fact_entries: Vec<TsgoTypeFactResultEntryV0>,
    pub span_type_fact_entries: Vec<TsgoSpanTypeFactResultEntryV0>,
}

impl TsgoTypeFactCollectionResultV0 {
    pub fn new(
        type_fact_entries: Vec<TsgoTypeFactResultEntryV0>,
        span_type_fact_entries: Vec<TsgoSpanTypeFactResultEntryV0>,
    ) -> Self {
        Self {
            type_fact_entries,
            span_type_fact_entries,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TsgoResolvedTypeV0 {
    pub kind: &'static str,
    pub values: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TsgoTypeFactCollectionPlanV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub workspace_root: String,
    pub config_path: String,
    pub target_count: usize,
    pub unique_file_count: usize,
    pub request_sequence: Vec<TsgoClientRequestStepV0>,
    pub parallelizable_groups: Vec<&'static str>,
    pub request_path_blocking_allowed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TsgoClientRequestStepV0 {
    pub order: usize,
    pub method: &'static str,
    pub request_count: usize,
    pub blocking_policy: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TsgoProcessCommandV0 {
    pub command: String,
    pub args: Vec<String>,
    pub cwd: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TsgoWorkspaceProcessConfigV0 {
    pub workspace_root: String,
    pub command: TsgoProcessCommandV0,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TsgoWorkspaceProcessSnapshotV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub workspace_root: String,
    pub command: String,
    pub args: Vec<String>,
    pub cwd: String,
    pub generation: u64,
    pub process_id: Option<u32>,
    pub running: bool,
    pub reused: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TsgoJsonRpcTransportSummaryV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub framing: &'static str,
    pub request_version: &'static str,
    pub supports_partial_reads: bool,
    pub error_policy: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TsgoJsonRpcOutboundRequestV0 {
    pub id: u64,
    pub method: String,
    pub frame: Vec<u8>,
}

#[derive(Debug, Default)]
pub struct TsgoTypeFactRpcClientV0 {
    next_id: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TsgoJsonRpcFrameErrorV0 {
    InvalidHeaderUtf8,
    MissingContentLength,
    InvalidContentLength(String),
    InvalidBodyUtf8,
    InvalidJson(String),
}

#[derive(Debug)]
pub enum TsgoJsonRpcIoErrorV0 {
    Io(io::Error),
    Frame(TsgoJsonRpcFrameErrorV0),
    MissingChildStdin,
    MissingChildStdout,
}

#[derive(Debug)]
pub enum TsgoJsonRpcProviderErrorV0 {
    Io(TsgoJsonRpcIoErrorV0),
    Encode(serde_json::Error),
    Cancelled { phase: &'static str },
    MissingResponse { method: String },
    UnexpectedResponseId { method: String },
    RpcError { method: String, message: String },
    MissingSnapshot,
}

#[derive(Debug, Default)]
pub struct TsgoWorkspaceProcessPoolV0 {
    processes: BTreeMap<String, ManagedTsgoWorkspaceProcessV0>,
    generation_counter: u64,
}

pub trait TsgoJsonRpcProviderTransportV0 {
    fn send_json_rpc_request(
        &mut self,
        workspace_root: &str,
        request: &TsgoJsonRpcOutboundRequestV0,
    ) -> Result<Option<serde_json::Value>, TsgoJsonRpcIoErrorV0>;

    fn recover_workspace(&mut self, _workspace_root: &str) -> Result<bool, TsgoJsonRpcIoErrorV0> {
        Ok(false)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TypeFactDocumentOverlayV0 {
    pub file_path: String,
    pub content: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TypeFactBackendKindV0 {
    TsgoIpc,
    Ts7Ipc,
    TsrsIpc,
    TsrsInProcess,
}

/// Pluggable type-fact oracle boundary consumed by `omena-lsp-server`,
/// `omena-cli`, and `@omena/napi` hosts.
///
/// Publishable `crates.io` binaries use the built-in `--api` IPC provider
/// (`TsgoJsonRpcTypeFactProviderV0`, speaking TypeScript 7.1 `tsc --api`,
/// legacy `tsgo --api`, or `tsrs --api`), while first-party distribution hosts
/// inject an in-process Rust `tsrs` oracle (`TsrsInProcessTypeFactOracleV0`)
/// with zero child processes and zero IPC serialization.
pub trait SourceTypeFactOracleV0: Send + fmt::Debug {
    fn provider_id(&self) -> &'static str;

    fn engine_fingerprint(&self) -> &str;

    /// Did this project's type facts possibly depend on this input? A false
    /// result requires an observed, complete read set for the project.
    fn may_have_read(&self, _workspace_root: &str, _config_path: &str, _path: &str) -> bool {
        true
    }

    /// Drop project-local resources without discarding shared editor inputs.
    fn release_workspace(&mut self, _workspace_root: &str) {}

    fn sync_overlay_documents(
        &mut self,
        _snapshot_id: u64,
        _overlays: &[TypeFactDocumentOverlayV0],
    ) {
    }

    fn collect_type_facts_batch(
        &mut self,
        request: &TsgoTypeFactRequestV0,
        span_request: &TsgoSpanTypeFactRequestV0,
        cancellation: &dyn TsgoCancellationTokenV0,
    ) -> Result<TsgoTypeFactCollectionResultV0, TsgoJsonRpcProviderErrorV0>;
}

#[derive(Debug)]
pub struct TsgoJsonRpcTypeFactProviderV0<TTransport> {
    transport: TTransport,
    rpc_client: TsgoTypeFactRpcClientV0,
}

impl<TTransport> SourceTypeFactOracleV0 for TsgoJsonRpcTypeFactProviderV0<TTransport>
where
    TTransport: TsgoJsonRpcProviderTransportV0 + Send + fmt::Debug,
{
    fn provider_id(&self) -> &'static str {
        TSGO_TYPE_ORACLE_PROVIDER_ID_V0
    }

    fn engine_fingerprint(&self) -> &str {
        "ipc:tsgo-api"
    }

    fn collect_type_facts_batch(
        &mut self,
        request: &TsgoTypeFactRequestV0,
        span_request: &TsgoSpanTypeFactRequestV0,
        cancellation: &dyn TsgoCancellationTokenV0,
    ) -> Result<TsgoTypeFactCollectionResultV0, TsgoJsonRpcProviderErrorV0> {
        if span_request.targets.is_empty() {
            let entries = self.collect_type_facts_with_policy_and_cancellation(
                request,
                TsgoProviderRetryPolicyV0::default(),
                cancellation,
            )?;
            Ok(TsgoTypeFactCollectionResultV0 {
                type_fact_entries: entries,
                span_type_fact_entries: Vec::new(),
            })
        } else {
            self.collect_type_facts_with_span_targets_once(request, span_request, cancellation)
        }
    }
}

pub fn summarize_omena_tsgo_client_boundary() -> OmenaTsgoClientBoundarySummaryV0 {
    OmenaTsgoClientBoundarySummaryV0 {
        schema_version: "0",
        product: "omena-tsgo-client.boundary",
        client_name: "omena-tsgo-client",
        runtime_model: "longLivedWorkspaceProcess",
        workspace_process_policy: WorkspaceProcessPolicyV0 {
            process_scope: "oneTsgoApiProcessPerWorkspace",
            startup_mode: "backgroundWarmup",
            shutdown_owner: "omena-lsp-server",
            max_workspace_processes: 1,
            default_checker_workers: 2,
        },
        request_path_policy: vec![
            "noTypeScriptCreateProgramOnRequestPath",
            "noSyncWorkspaceFallbackOnRequestPath",
            "returnUnresolvedWhenTsgoUnavailable",
            "cooperativeCancellationBeforeTsgoRequest",
            "releaseSnapshotsAfterBatch",
        ],
        api_methods: tsgo_api_methods(),
        type_fact_contract: TypeFactContractV0 {
            input_contract: "TsgoTypeFactRequestV0",
            target_identity: vec!["filePath", "expressionId", "position"],
            output_contract: "TsgoTypeFactResultEntryV0[]",
            unresolved_behavior: "unavailable or non-literal types become unresolvable",
            project_miss_behavior: "project miss returns unresolvable without entering current-ts fallback",
        },
        provider_capabilities: ProviderCapabilitiesV0 {
            provider_id: TSGO_TYPE_ORACLE_PROVIDER_ID_V0,
            provider_kind: TSGO_TYPE_ORACLE_PROVIDER_KIND_V0,
            capability_surface: "sourceBindingTypeFactResolution",
            input_contract: "TsgoTypeFactRequestV0",
            output_contract: "TsgoTypeFactResultEntryV0[]",
            fallback_discipline: ProviderUnresolvedDisciplineV0::UnknownNotGuess,
            unknown_precision_value_domain: ValueDomainPrecisionV1::Unknown,
            downgrade_provenance: TSGO_UNKNOWN_PRECISION_PROVENANCE_V0,
        },
        lifecycle: TsgoClientLifecycleV0 {
            open_project_method: "updateSnapshot",
            snapshot_release_method: "release",
            cancellation_boundary: "before getTypeAtPosition batch",
            stale_result_policy: "discard when document version or config hash changes",
        },
        recovery_policy: TsgoRecoveryPolicyV0 {
            retry_scope: "wholeTypeFactBatch",
            max_batch_attempts: 2,
            recoverable_errors: vec!["io", "missingResponse", "unexpectedResponseId"],
            recovery_action: "restartWorkspaceProcessThenReplayBatch",
            snapshot_policy: "discardPreviousSnapshotAndOpenFreshSnapshot",
        },
        ready_surfaces: vec![
            "tsgoApiInvocationArgs",
            "typeFactRequestContract",
            "typeFactResultContract",
            "requestSequencePlan",
            "persistentWorkspaceProcessPool",
            "jsonRpcContentLengthTransport",
            "jsonRpcProcessIo",
            "jsonRpcTypeFactProviderImplementation",
            "recoverableBatchRetry",
            "workspaceProcessRecovery",
            "providerCancellationTokenBoundary",
            "typeFactRpcClient",
            "typeFactResultReducer",
            "phase3SourceProviderExitGate",
        ],
        cme_coupled_surfaces: vec![
            "server/engine-host-node/src/tsgo-type-fact-collector.ts",
            "server/engine-host-node/src/type-fact-collector.ts",
        ],
        next_decoupling_targets: vec![
            "lspCancellationTokenWireup",
            "incrementalSnapshotDiff",
            "sourceProviderDirectRustAdapter",
        ],
    }
}

impl Default for TsgoProviderRetryPolicyV0 {
    fn default() -> Self {
        Self {
            max_batch_attempts: 2,
        }
    }
}

pub fn unresolvable_tsgo_type() -> TsgoResolvedTypeV0 {
    TsgoResolvedTypeV0 {
        kind: "unresolvable",
        values: Vec::new(),
    }
}

pub fn union_tsgo_type(values: impl IntoIterator<Item = String>) -> TsgoResolvedTypeV0 {
    TsgoResolvedTypeV0 {
        kind: "union",
        values: values
            .into_iter()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect(),
    }
}

pub fn reduce_tsgo_type_response(
    type_response: &serde_json::Value,
    union_members: &[serde_json::Value],
) -> TsgoResolvedTypeV0 {
    if let Some(value) = literal_type_response_value(type_response) {
        return union_tsgo_type([value]);
    }

    let flags = type_response
        .get("flags")
        .and_then(serde_json::Value::as_u64)
        .unwrap_or_default();
    if flags & !TSGO_TYPE_FLAGS_ENUM_LITERAL != TSGO_TYPE_FLAGS_UNION
        || union_members.len() > TSGO_EXACT_DOMAIN_MEMBER_LIMIT_V0
    {
        return unresolvable_tsgo_type();
    }

    // The V0 position protocol has no partial result. A proper subset of a
    // union would turn unknown uses into false evidence of absence.
    let mut values = Vec::new();
    for member in union_members {
        if is_exact_domain_nullish_tsgo_type_response(member) {
            continue;
        }
        let Some(value) = literal_type_response_value(member) else {
            return unresolvable_tsgo_type();
        };
        values.push(value);
    }

    if values.is_empty() {
        unresolvable_tsgo_type()
    } else {
        union_tsgo_type(values)
    }
}

pub fn build_tsgo_type_fact_result_entry(
    target: &TsgoTypeFactTargetV0,
    type_response: &serde_json::Value,
    union_members: &[serde_json::Value],
) -> TsgoTypeFactResultEntryV0 {
    TsgoTypeFactResultEntryV0 {
        file_path: target.file_path.clone(),
        expression_id: target.expression_id.clone(),
        resolved_type: reduce_tsgo_type_response(type_response, union_members),
    }
}

impl TsgoTypeFactRpcClientV0 {
    pub fn initialize(&mut self) -> Result<TsgoJsonRpcOutboundRequestV0, serde_json::Error> {
        self.request("initialize", None)
    }

    fn create_snapshot_internal(
        &mut self,
        config_path: &str,
    ) -> Result<TsgoJsonRpcOutboundRequestV0, serde_json::Error> {
        self.request(
            "createSnapshot",
            Some(serde_json::json!({
                "openProject": config_path,
                "openProjects": [config_path],
            })),
        )
    }

    pub fn update_snapshot(
        &mut self,
        config_path: &str,
    ) -> Result<TsgoJsonRpcOutboundRequestV0, serde_json::Error> {
        self.request(
            "updateSnapshot",
            Some(serde_json::json!({
                "openProject": config_path,
                "openProjects": [config_path],
            })),
        )
    }

    pub fn get_default_project_for_file(
        &mut self,
        snapshot: &str,
        file_path: &str,
    ) -> Result<TsgoJsonRpcOutboundRequestV0, serde_json::Error> {
        self.get_default_project_for_file_with_snapshot(
            &serde_json::Value::String(snapshot.to_string()),
            file_path,
        )
    }

    fn get_default_project_for_file_with_snapshot(
        &mut self,
        snapshot: &serde_json::Value,
        file_path: &str,
    ) -> Result<TsgoJsonRpcOutboundRequestV0, serde_json::Error> {
        self.request(
            "getDefaultProjectForFile",
            Some(serde_json::json!({
                "snapshot": snapshot,
                "file": file_path,
            })),
        )
    }

    pub fn get_type_at_position(
        &mut self,
        snapshot: &str,
        project: &str,
        target: &TsgoTypeFactTargetV0,
    ) -> Result<TsgoJsonRpcOutboundRequestV0, serde_json::Error> {
        self.get_type_at_position_with_snapshot(
            &serde_json::Value::String(snapshot.to_string()),
            &serde_json::Value::String(project.to_string()),
            target,
        )
    }

    fn get_type_at_position_with_snapshot(
        &mut self,
        snapshot: &serde_json::Value,
        project: &serde_json::Value,
        target: &TsgoTypeFactTargetV0,
    ) -> Result<TsgoJsonRpcOutboundRequestV0, serde_json::Error> {
        self.request(
            "getTypeAtPosition",
            Some(serde_json::json!({
                "snapshot": snapshot,
                "project": project,
                "file": target.file_path,
                "position": target.position,
            })),
        )
    }

    pub fn get_source_file(
        &mut self,
        snapshot: &str,
        project: &str,
        file_path: &str,
    ) -> Result<TsgoJsonRpcOutboundRequestV0, serde_json::Error> {
        self.get_source_file_with_snapshot(
            &serde_json::Value::String(snapshot.to_string()),
            &serde_json::Value::String(project.to_string()),
            file_path,
        )
    }

    fn get_source_file_with_snapshot(
        &mut self,
        snapshot: &serde_json::Value,
        project: &serde_json::Value,
        file_path: &str,
    ) -> Result<TsgoJsonRpcOutboundRequestV0, serde_json::Error> {
        self.request(
            "getSourceFile",
            Some(serde_json::json!({
                "snapshot": snapshot,
                "project": project,
                "file": file_path,
            })),
        )
    }

    pub fn get_type_at_exact_span(
        &mut self,
        snapshot: &str,
        project: &str,
        location: &str,
    ) -> Result<TsgoJsonRpcOutboundRequestV0, serde_json::Error> {
        self.get_type_at_exact_span_with_snapshot(
            &serde_json::Value::String(snapshot.to_string()),
            &serde_json::Value::String(project.to_string()),
            location,
        )
    }

    fn get_type_at_exact_span_with_snapshot(
        &mut self,
        snapshot: &serde_json::Value,
        project: &serde_json::Value,
        location: &str,
    ) -> Result<TsgoJsonRpcOutboundRequestV0, serde_json::Error> {
        self.request(
            "getTypeAtLocation",
            Some(serde_json::json!({
                "snapshot": snapshot,
                "project": project,
                "location": location,
            })),
        )
    }

    pub fn get_types_of_type(
        &mut self,
        snapshot: &str,
        type_id: &str,
    ) -> Result<TsgoJsonRpcOutboundRequestV0, serde_json::Error> {
        self.get_types_of_type_with_handles(
            &serde_json::Value::String(snapshot.to_string()),
            &serde_json::Value::String(type_id.to_string()),
            None,
        )
    }

    fn get_types_of_type_with_handles(
        &mut self,
        snapshot: &serde_json::Value,
        type_id: &serde_json::Value,
        project: Option<&serde_json::Value>,
    ) -> Result<TsgoJsonRpcOutboundRequestV0, serde_json::Error> {
        self.request(
            "getTypesOfType",
            Some(serde_json::json!({
                "snapshot": snapshot,
                "type": type_id,
                "objectId": type_id,
                "project": project,
            })),
        )
    }

    pub fn release(
        &mut self,
        handle: &str,
    ) -> Result<TsgoJsonRpcOutboundRequestV0, serde_json::Error> {
        self.release_snapshot_handle(&serde_json::Value::String(handle.to_string()))
    }

    fn release_snapshot_handle(
        &mut self,
        snapshot: &serde_json::Value,
    ) -> Result<TsgoJsonRpcOutboundRequestV0, serde_json::Error> {
        self.request(
            "release",
            Some(serde_json::json!({
                "handle": snapshot,
                "snapshot": snapshot,
            })),
        )
    }

    fn request(
        &mut self,
        method: &str,
        params: Option<serde_json::Value>,
    ) -> Result<TsgoJsonRpcOutboundRequestV0, serde_json::Error> {
        self.next_id += 1;
        Ok(TsgoJsonRpcOutboundRequestV0 {
            id: self.next_id,
            method: method.to_string(),
            frame: encode_tsgo_json_rpc_request(self.next_id, method, params)?,
        })
    }
}

pub fn summarize_tsgo_json_rpc_transport() -> TsgoJsonRpcTransportSummaryV0 {
    TsgoJsonRpcTransportSummaryV0 {
        schema_version: "0",
        product: "omena-tsgo-client.json-rpc-transport",
        framing: "Content-Length header followed by UTF-8 JSON body",
        request_version: "2.0",
        supports_partial_reads: true,
        error_policy: "malformed frames fail fast; incomplete frames stay buffered",
    }
}

pub fn tsgo_api_methods() -> Vec<TsgoApiMethodV0> {
    vec![
        TsgoApiMethodV0 {
            method: "initialize",
            phase: "startup",
            purpose: "start tsgo API session",
            request_group: "session",
        },
        TsgoApiMethodV0 {
            method: "updateSnapshot",
            phase: "workspaceSnapshot",
            purpose: "open project config and obtain snapshot handle",
            request_group: "snapshot",
        },
        TsgoApiMethodV0 {
            method: "getDefaultProjectForFile",
            phase: "projectMapping",
            purpose: "map each source file to a tsgo project",
            request_group: "perUniqueFile",
        },
        TsgoApiMethodV0 {
            method: "getTypeAtPosition",
            phase: "typeFacts",
            purpose: "read source expression type at target offset",
            request_group: "perTarget",
        },
        TsgoApiMethodV0 {
            method: "getSourceFile",
            phase: "typeFacts",
            purpose: "read the native syntax tree for exact-span node identity",
            request_group: "perUniqueFile",
        },
        TsgoApiMethodV0 {
            method: "getTypeAtLocation",
            phase: "typeFacts",
            purpose: "read the type of one exact syntax-node identity",
            request_group: "perSpanTarget",
        },
        TsgoApiMethodV0 {
            method: "getTypesOfType",
            phase: "typeFacts",
            purpose: "expand union members into finite string facts",
            request_group: "perUnionType",
        },
        TsgoApiMethodV0 {
            method: "release",
            phase: "cleanup",
            purpose: "release snapshot handles after a batch",
            request_group: "snapshot",
        },
    ]
}

pub fn encode_tsgo_json_rpc_request(
    id: u64,
    method: &str,
    params: Option<serde_json::Value>,
) -> Result<Vec<u8>, serde_json::Error> {
    let mut request = serde_json::Map::new();
    request.insert("jsonrpc".to_string(), serde_json::json!("2.0"));
    request.insert("id".to_string(), serde_json::json!(id));
    request.insert("method".to_string(), serde_json::json!(method));
    if let Some(params) = params {
        request.insert("params".to_string(), params);
    }
    encode_tsgo_json_rpc_message(&serde_json::Value::Object(request))
}

pub fn encode_tsgo_json_rpc_message(
    message: &serde_json::Value,
) -> Result<Vec<u8>, serde_json::Error> {
    let body = serde_json::to_vec(message)?;
    let mut frame = format!("Content-Length: {}\r\n\r\n", body.len()).into_bytes();
    frame.extend(body);
    Ok(frame)
}

pub fn drain_tsgo_json_rpc_frames(
    buffer: &mut Vec<u8>,
) -> Result<Vec<serde_json::Value>, TsgoJsonRpcFrameErrorV0> {
    let mut messages = Vec::new();

    while let Some(header_end) = find_header_end(buffer) {
        let header = std::str::from_utf8(&buffer[..header_end])
            .map_err(|_| TsgoJsonRpcFrameErrorV0::InvalidHeaderUtf8)?;
        let length = content_length_from_header(header)?;
        let body_start = header_end + 4;
        let body_end = body_start + length;
        if buffer.len() < body_end {
            break;
        }

        let body = std::str::from_utf8(&buffer[body_start..body_end])
            .map_err(|_| TsgoJsonRpcFrameErrorV0::InvalidBodyUtf8)?;
        let message = serde_json::from_str(body)
            .map_err(|error| TsgoJsonRpcFrameErrorV0::InvalidJson(error.to_string()))?;
        messages.push(message);
        buffer.drain(..body_end);
    }

    Ok(messages)
}

pub fn write_tsgo_json_rpc_request(
    writer: &mut impl Write,
    request: &TsgoJsonRpcOutboundRequestV0,
) -> io::Result<()> {
    writer.write_all(&request.frame)?;
    writer.flush()
}

pub fn read_tsgo_json_rpc_message(
    reader: &mut impl Read,
    buffer: &mut Vec<u8>,
) -> Result<Option<serde_json::Value>, TsgoJsonRpcIoErrorV0> {
    loop {
        if let Some(message) = drain_tsgo_json_rpc_frames(buffer)?.into_iter().next() {
            return Ok(Some(message));
        }

        let mut chunk = [0; 8192];
        let read = reader.read(&mut chunk)?;
        if read == 0 {
            return Ok(None);
        }
        buffer.extend_from_slice(&chunk[..read]);
    }
}

pub fn build_tsgo_api_args(workspace_root: &str, checkers: Option<usize>) -> Vec<String> {
    let mut args = vec![
        "--api".to_string(),
        "--async".to_string(),
        "--cwd".to_string(),
        workspace_root.to_string(),
    ];

    if let Some(checkers) = checkers {
        args.push("--checkers".to_string());
        args.push(checkers.to_string());
    }

    args
}

pub fn build_tsgo_process_command(
    tsgo_path: &str,
    workspace_root: &str,
    checkers: Option<usize>,
) -> TsgoProcessCommandV0 {
    TsgoProcessCommandV0 {
        command: tsgo_path.to_string(),
        args: build_tsgo_api_args(workspace_root, checkers),
        cwd: workspace_root.to_string(),
    }
}

/// Builds a `--api` IPC command targeting official TypeScript 7.1 `tsc`.
pub fn build_ts7_process_command(
    tsc_path: &str,
    workspace_root: &str,
    checkers: Option<usize>,
) -> TsgoProcessCommandV0 {
    TsgoProcessCommandV0 {
        command: tsc_path.to_string(),
        args: build_tsgo_api_args(workspace_root, checkers),
        cwd: workspace_root.to_string(),
    }
}

/// Builds a `--api` IPC command targeting `oxc-project/tsrs` (which emulates
/// the TypeScript 7 `--api` wire protocol via `tsrs_api_codec`).
pub fn build_tsrs_process_command(
    tsrs_path: &str,
    workspace_root: &str,
    checkers: Option<usize>,
) -> TsgoProcessCommandV0 {
    TsgoProcessCommandV0 {
        command: tsrs_path.to_string(),
        args: build_tsgo_api_args(workspace_root, checkers),
        cwd: workspace_root.to_string(),
    }
}

pub fn plan_tsgo_type_fact_collection(
    request: &TsgoTypeFactRequestV0,
) -> TsgoTypeFactCollectionPlanV0 {
    let unique_files = request
        .targets
        .iter()
        .map(|target| target.file_path.clone())
        .collect::<BTreeSet<_>>();
    let target_count = request.targets.len();

    TsgoTypeFactCollectionPlanV0 {
        schema_version: "0",
        product: "omena-tsgo-client.type-fact-collection-plan",
        workspace_root: request.workspace_root.clone(),
        config_path: request.config_path.clone(),
        target_count,
        unique_file_count: unique_files.len(),
        request_sequence: vec![
            request_step(1, "initialize", 1, "startupOnly"),
            request_step(2, "updateSnapshot", 1, "backgroundOrBatch"),
            request_step(
                3,
                "getDefaultProjectForFile",
                unique_files.len(),
                "cancelBeforeBatch",
            ),
            request_step(4, "getTypeAtPosition", target_count, "cancelBeforeBatch"),
            request_step(5, "getTypesOfType", target_count, "onlyWhenUnion"),
            request_step(6, "release", 1, "alwaysAfterSnapshotBatch"),
        ],
        parallelizable_groups: vec![
            "getDefaultProjectForFileByUniqueFile",
            "getTypeAtPositionByTarget",
            "getTypesOfTypeByUnionMember",
        ],
        request_path_blocking_allowed: false,
    }
}

impl fmt::Display for TsgoJsonRpcFrameErrorV0 {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidHeaderUtf8 => formatter.write_str("tsgo JSON-RPC header is not UTF-8"),
            Self::MissingContentLength => {
                formatter.write_str("tsgo JSON-RPC frame is missing Content-Length")
            }
            Self::InvalidContentLength(value) => {
                write!(
                    formatter,
                    "tsgo JSON-RPC Content-Length is invalid: {value}"
                )
            }
            Self::InvalidBodyUtf8 => formatter.write_str("tsgo JSON-RPC body is not UTF-8"),
            Self::InvalidJson(value) => write!(formatter, "tsgo JSON-RPC body is invalid: {value}"),
        }
    }
}

impl std::error::Error for TsgoJsonRpcFrameErrorV0 {}

impl fmt::Display for TsgoJsonRpcIoErrorV0 {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(formatter, "tsgo JSON-RPC I/O failed: {error}"),
            Self::Frame(error) => write!(formatter, "tsgo JSON-RPC frame failed: {error}"),
            Self::MissingChildStdin => formatter.write_str("tsgo child process stdin is missing"),
            Self::MissingChildStdout => formatter.write_str("tsgo child process stdout is missing"),
        }
    }
}

impl std::error::Error for TsgoJsonRpcIoErrorV0 {}

impl fmt::Display for TsgoJsonRpcProviderErrorV0 {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(formatter, "tsgo JSON-RPC provider I/O failed: {error}"),
            Self::Encode(error) => {
                write!(
                    formatter,
                    "tsgo JSON-RPC provider request encode failed: {error}"
                )
            }
            Self::Cancelled { phase } => {
                write!(
                    formatter,
                    "tsgo JSON-RPC provider request cancelled at {phase}"
                )
            }
            Self::MissingResponse { method } => {
                write!(
                    formatter,
                    "tsgo JSON-RPC provider missing response for {method}"
                )
            }
            Self::UnexpectedResponseId { method } => {
                write!(
                    formatter,
                    "tsgo JSON-RPC provider received unexpected response id for {method}"
                )
            }
            Self::RpcError { method, message } => {
                write!(
                    formatter,
                    "tsgo JSON-RPC provider request {method} failed: {message}"
                )
            }
            Self::MissingSnapshot => formatter.write_str("tsgo JSON-RPC provider missing snapshot"),
        }
    }
}

impl std::error::Error for TsgoJsonRpcProviderErrorV0 {}

impl TsgoJsonRpcProviderErrorV0 {
    pub fn is_recoverable(&self) -> bool {
        matches!(
            self,
            Self::Io(_) | Self::MissingResponse { .. } | Self::UnexpectedResponseId { .. }
        )
    }
}

impl From<io::Error> for TsgoJsonRpcIoErrorV0 {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<TsgoJsonRpcFrameErrorV0> for TsgoJsonRpcIoErrorV0 {
    fn from(error: TsgoJsonRpcFrameErrorV0) -> Self {
        Self::Frame(error)
    }
}

impl From<TsgoJsonRpcIoErrorV0> for TsgoJsonRpcProviderErrorV0 {
    fn from(error: TsgoJsonRpcIoErrorV0) -> Self {
        Self::Io(error)
    }
}

impl From<serde_json::Error> for TsgoJsonRpcProviderErrorV0 {
    fn from(error: serde_json::Error) -> Self {
        Self::Encode(error)
    }
}

impl TsgoWorkspaceProcessPoolV0 {
    pub fn ensure_workspace_process(
        &mut self,
        config: TsgoWorkspaceProcessConfigV0,
    ) -> io::Result<TsgoWorkspaceProcessSnapshotV0> {
        if let Some(existing) = self.processes.get_mut(config.workspace_root.as_str())
            && existing.config.command == config.command
            && existing.is_running()?
        {
            return Ok(existing.snapshot(true));
        }

        if let Some(mut previous) = self.processes.remove(config.workspace_root.as_str()) {
            previous.shutdown()?;
        }

        self.generation_counter += 1;
        let process = ManagedTsgoWorkspaceProcessV0::spawn(config, self.generation_counter)?;
        let snapshot = process.snapshot(false);
        self.processes
            .insert(process.config.workspace_root.clone(), process);
        Ok(snapshot)
    }

    pub fn restart_workspace_process(
        &mut self,
        workspace_root: &str,
    ) -> io::Result<Option<TsgoWorkspaceProcessSnapshotV0>> {
        let Some(mut previous) = self.processes.remove(workspace_root) else {
            return Ok(None);
        };
        let config = previous.config.clone();
        previous.shutdown()?;

        self.generation_counter += 1;
        let process = ManagedTsgoWorkspaceProcessV0::spawn(config, self.generation_counter)?;
        let snapshot = process.snapshot(false);
        self.processes
            .insert(process.config.workspace_root.clone(), process);
        Ok(Some(snapshot))
    }

    pub fn shutdown_workspace(&mut self, workspace_root: &str) -> io::Result<bool> {
        let Some(mut process) = self.processes.remove(workspace_root) else {
            return Ok(false);
        };
        process.shutdown()?;
        Ok(true)
    }

    pub fn send_json_rpc_request(
        &mut self,
        workspace_root: &str,
        request: &TsgoJsonRpcOutboundRequestV0,
    ) -> Result<Option<serde_json::Value>, TsgoJsonRpcIoErrorV0> {
        let Some(process) = self.processes.get_mut(workspace_root) else {
            return Ok(None);
        };
        process.send_json_rpc_request(request)
    }

    pub fn shutdown_all(&mut self) -> io::Result<usize> {
        let mut count = 0;
        let workspace_roots = self.processes.keys().cloned().collect::<Vec<_>>();
        for workspace_root in workspace_roots {
            if self.shutdown_workspace(workspace_root.as_str())? {
                count += 1;
            }
        }
        Ok(count)
    }

    pub fn len(&self) -> usize {
        self.processes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.processes.is_empty()
    }
}

impl TsgoJsonRpcProviderTransportV0 for TsgoWorkspaceProcessPoolV0 {
    fn send_json_rpc_request(
        &mut self,
        workspace_root: &str,
        request: &TsgoJsonRpcOutboundRequestV0,
    ) -> Result<Option<serde_json::Value>, TsgoJsonRpcIoErrorV0> {
        TsgoWorkspaceProcessPoolV0::send_json_rpc_request(self, workspace_root, request)
    }

    fn recover_workspace(&mut self, workspace_root: &str) -> Result<bool, TsgoJsonRpcIoErrorV0> {
        self.restart_workspace_process(workspace_root)
            .map(|snapshot| snapshot.is_some())
            .map_err(TsgoJsonRpcIoErrorV0::Io)
    }
}

impl Drop for TsgoWorkspaceProcessPoolV0 {
    fn drop(&mut self) {
        let _ = self.shutdown_all();
    }
}

impl<TTransport> TsgoJsonRpcTypeFactProviderV0<TTransport>
where
    TTransport: TsgoJsonRpcProviderTransportV0,
{
    pub fn new(transport: TTransport) -> Self {
        Self {
            transport,
            rpc_client: TsgoTypeFactRpcClientV0::default(),
        }
    }

    pub fn into_transport(self) -> TTransport {
        self.transport
    }

    pub fn collect_type_facts(
        &mut self,
        request: &TsgoTypeFactRequestV0,
    ) -> Result<Vec<TsgoTypeFactResultEntryV0>, TsgoJsonRpcProviderErrorV0> {
        self.collect_type_facts_with_policy(request, TsgoProviderRetryPolicyV0::default())
    }

    pub fn collect_type_facts_with_span_targets(
        &mut self,
        request: &TsgoTypeFactRequestV0,
        span_request: &TsgoSpanTypeFactRequestV0,
    ) -> Result<TsgoTypeFactCollectionResultV0, TsgoJsonRpcProviderErrorV0> {
        let retry_policy = TsgoProviderRetryPolicyV0::default();
        let max_attempts = retry_policy.max_batch_attempts.max(1);
        let mut attempt = 1;
        loop {
            match self.collect_type_facts_with_span_targets_once(
                request,
                span_request,
                &TsgoNeverCancelledTokenV0,
            ) {
                Ok(result) => return Ok(result),
                Err(error) if attempt < max_attempts && error.is_recoverable() => {
                    if !self
                        .transport
                        .recover_workspace(request.workspace_root.as_str())?
                    {
                        return Err(error);
                    }
                    attempt += 1;
                }
                Err(error) => return Err(error),
            }
        }
    }

    pub fn collect_type_facts_with_policy(
        &mut self,
        request: &TsgoTypeFactRequestV0,
        retry_policy: TsgoProviderRetryPolicyV0,
    ) -> Result<Vec<TsgoTypeFactResultEntryV0>, TsgoJsonRpcProviderErrorV0> {
        self.collect_type_facts_with_policy_and_cancellation(
            request,
            retry_policy,
            &TsgoNeverCancelledTokenV0,
        )
    }

    pub fn collect_type_facts_with_policy_and_cancellation(
        &mut self,
        request: &TsgoTypeFactRequestV0,
        retry_policy: TsgoProviderRetryPolicyV0,
        cancellation: &dyn TsgoCancellationTokenV0,
    ) -> Result<Vec<TsgoTypeFactResultEntryV0>, TsgoJsonRpcProviderErrorV0> {
        let max_attempts = retry_policy.max_batch_attempts.max(1);
        let mut attempt = 1;

        loop {
            match self.collect_type_facts_once(request, cancellation) {
                Ok(entries) => return Ok(entries),
                Err(error) if attempt < max_attempts && error.is_recoverable() => {
                    if !self
                        .transport
                        .recover_workspace(request.workspace_root.as_str())?
                    {
                        return Err(error);
                    }
                    attempt += 1;
                }
                Err(error) => return Err(error),
            }
        }
    }

    fn open_initial_snapshot(
        &mut self,
        workspace_root: &str,
        config_path: &str,
    ) -> Result<serde_json::Value, TsgoJsonRpcProviderErrorV0> {
        let snapshot_request = {
            let Self { rpc_client, .. } = self;
            rpc_client.update_snapshot(config_path)?
        };
        let snapshot_result = match self.send_result(workspace_root, &snapshot_request) {
            Ok(result) => result,
            Err(TsgoJsonRpcProviderErrorV0::RpcError { .. }) => {
                // TypeScript 7.1 (`tsc --api` and `tsrs --api`) split initial
                // snapshot creation into `createSnapshot`.
                let create_request = {
                    let Self { rpc_client, .. } = self;
                    rpc_client.create_snapshot_internal(config_path)?
                };
                self.send_result(workspace_root, &create_request)?
            }
            Err(other) => return Err(other),
        };
        snapshot_result
            .get("snapshot")
            .filter(|handle| handle.is_string() || handle.is_number())
            .ok_or(TsgoJsonRpcProviderErrorV0::MissingSnapshot)
            .cloned()
    }

    fn collect_type_facts_once(
        &mut self,
        request: &TsgoTypeFactRequestV0,
        cancellation: &dyn TsgoCancellationTokenV0,
    ) -> Result<Vec<TsgoTypeFactResultEntryV0>, TsgoJsonRpcProviderErrorV0> {
        ensure_tsgo_request_not_cancelled(cancellation, "beforeBatch")?;

        let initialize_request = self.rpc_client.initialize()?;
        self.send_result(request.workspace_root.as_str(), &initialize_request)?;

        let snapshot = self.open_initial_snapshot(
            request.workspace_root.as_str(),
            request.config_path.as_str(),
        )?;

        let collection_result =
            self.collect_type_facts_for_snapshot(request, &snapshot, cancellation);
        let release_result = self.release_snapshot(request.workspace_root.as_str(), &snapshot);

        match (collection_result, release_result) {
            (Ok(entries), Ok(())) => Ok(entries),
            (Err(error), _) => Err(error),
            (Ok(_), Err(error)) => Err(error),
        }
    }

    fn collect_type_facts_with_span_targets_once(
        &mut self,
        request: &TsgoTypeFactRequestV0,
        span_request: &TsgoSpanTypeFactRequestV0,
        cancellation: &dyn TsgoCancellationTokenV0,
    ) -> Result<TsgoTypeFactCollectionResultV0, TsgoJsonRpcProviderErrorV0> {
        if request.workspace_root != span_request.workspace_root
            || request.config_path != span_request.config_path
        {
            return Err(TsgoJsonRpcProviderErrorV0::RpcError {
                method: "typeFactBatchContext".to_string(),
                message: "position and span requests must share a workspace and config".to_string(),
            });
        }
        ensure_tsgo_request_not_cancelled(cancellation, "beforeBatch")?;
        let initialize_request = self.rpc_client.initialize()?;
        self.send_result(request.workspace_root.as_str(), &initialize_request)?;
        let snapshot = self.open_initial_snapshot(
            request.workspace_root.as_str(),
            request.config_path.as_str(),
        )?;

        let type_fact_entries =
            self.collect_type_facts_for_snapshot(request, &snapshot, cancellation);
        let span_type_fact_entries =
            self.collect_span_type_facts_for_snapshot(span_request, &snapshot, cancellation);
        let release_result = self.release_snapshot(request.workspace_root.as_str(), &snapshot);

        match (type_fact_entries, span_type_fact_entries, release_result) {
            (Ok(type_fact_entries), Ok(span_type_fact_entries), Ok(())) => {
                Ok(TsgoTypeFactCollectionResultV0 {
                    type_fact_entries,
                    span_type_fact_entries,
                })
            }
            (Err(error), _, _) | (_, Err(error), _) | (_, _, Err(error)) => Err(error),
        }
    }

    fn collect_type_facts_for_snapshot(
        &mut self,
        request: &TsgoTypeFactRequestV0,
        snapshot: &serde_json::Value,
        cancellation: &dyn TsgoCancellationTokenV0,
    ) -> Result<Vec<TsgoTypeFactResultEntryV0>, TsgoJsonRpcProviderErrorV0> {
        ensure_tsgo_request_not_cancelled(cancellation, "beforeProjectResolution")?;
        let project_by_file = self.resolve_projects_by_file(request, snapshot)?;
        ensure_tsgo_request_not_cancelled(cancellation, "beforeGetTypeAtPositionBatch")?;
        request
            .targets
            .iter()
            .map(|target| {
                ensure_tsgo_request_not_cancelled(cancellation, "beforeGetTypeAtPosition")?;
                let Some(Some(project)) = project_by_file.get(target.file_path.as_str()) else {
                    return Ok(TsgoTypeFactResultEntryV0 {
                        file_path: target.file_path.clone(),
                        expression_id: target.expression_id.clone(),
                        resolved_type: unresolvable_tsgo_type(),
                    });
                };
                let type_request = self
                    .rpc_client
                    .get_type_at_position_with_snapshot(snapshot, project, target)?;
                let type_response =
                    self.send_result(request.workspace_root.as_str(), &type_request)?;
                let resolved_type = self.resolve_type_response(
                    request.workspace_root.as_str(),
                    snapshot,
                    project,
                    &type_response,
                )?;
                Ok(TsgoTypeFactResultEntryV0 {
                    file_path: target.file_path.clone(),
                    expression_id: target.expression_id.clone(),
                    resolved_type,
                })
            })
            .collect()
    }

    fn extract_project_handle(project_response: &serde_json::Value) -> Option<serde_json::Value> {
        project_response
            .get("handle")
            .filter(|value| value.is_number() || value.is_string())
            .or_else(|| {
                project_response
                    .get("id")
                    .filter(|value| value.is_number() || value.is_string())
            })
            .cloned()
    }

    fn resolve_projects_by_file(
        &mut self,
        request: &TsgoTypeFactRequestV0,
        snapshot: &serde_json::Value,
    ) -> Result<BTreeMap<String, Option<serde_json::Value>>, TsgoJsonRpcProviderErrorV0> {
        let unique_files = request
            .targets
            .iter()
            .map(|target| target.file_path.as_str())
            .collect::<BTreeSet<_>>();
        let mut projects = BTreeMap::new();
        for file_path in unique_files {
            let project_request = self
                .rpc_client
                .get_default_project_for_file_with_snapshot(snapshot, file_path)?;
            let project_response =
                self.send_result(request.workspace_root.as_str(), &project_request)?;
            projects.insert(
                file_path.to_string(),
                Self::extract_project_handle(&project_response),
            );
        }
        Ok(projects)
    }

    fn collect_span_type_facts_for_snapshot(
        &mut self,
        request: &TsgoSpanTypeFactRequestV0,
        snapshot: &serde_json::Value,
        cancellation: &dyn TsgoCancellationTokenV0,
    ) -> Result<Vec<TsgoSpanTypeFactResultEntryV0>, TsgoJsonRpcProviderErrorV0> {
        ensure_tsgo_request_not_cancelled(cancellation, "beforeSpanProjectResolution")?;
        let unique_files = request
            .targets
            .iter()
            .map(|target| target.file_path.as_str())
            .collect::<BTreeSet<_>>();
        let mut project_by_file = BTreeMap::new();
        for file_path in unique_files {
            let project_request = self
                .rpc_client
                .get_default_project_for_file_with_snapshot(snapshot, file_path)?;
            let project_response =
                self.send_result(request.workspace_root.as_str(), &project_request)?;
            project_by_file.insert(
                file_path.to_string(),
                Self::extract_project_handle(&project_response),
            );
        }
        let mut source_by_file: BTreeMap<String, Option<ParsedBinaryAstSourceFile>> =
            BTreeMap::new();
        for (file_path, project) in &project_by_file {
            let Some(project) = project else {
                continue;
            };
            let source_request = self.rpc_client.get_source_file_with_snapshot(
                snapshot,
                project,
                file_path.as_str(),
            )?;
            let source_response =
                self.send_result(request.workspace_root.as_str(), &source_request)?;
            source_by_file.insert(
                file_path.clone(),
                ParsedBinaryAstSourceFile::parse(&source_response),
            );
        }

        request
            .targets
            .iter()
            .map(|target| {
                ensure_tsgo_request_not_cancelled(cancellation, "beforeExactSpanTypeFact")?;
                let Some(Some(project)) = project_by_file.get(target.file_path.as_str()) else {
                    return Ok(refused_span_type_fact(
                        target,
                        TSGO_SPAN_TYPE_FACT_REASON_PROJECT_MISS_V0,
                        false,
                        0,
                        0,
                    ));
                };
                let Some(parsed_source) = source_by_file.get(target.file_path.as_str()) else {
                    return Ok(refused_span_type_fact(
                        target,
                        TSGO_SPAN_TYPE_FACT_REASON_SOURCE_FILE_MISS_V0,
                        false,
                        0,
                        0,
                    ));
                };
                let Some(location) = parsed_source
                    .as_ref()
                    .and_then(|ast| ast.exact_span_node_location(target, snapshot.is_number()))
                else {
                    return Ok(refused_span_type_fact(
                        target,
                        TSGO_SPAN_TYPE_FACT_REASON_NODE_SPAN_MISMATCH_V0,
                        false,
                        0,
                        0,
                    ));
                };
                let type_request = self.rpc_client.get_type_at_exact_span_with_snapshot(
                    snapshot,
                    project,
                    location.as_str(),
                )?;
                let type_response =
                    self.send_result(request.workspace_root.as_str(), &type_request)?;
                self.resolve_exact_span_type_response(
                    request.workspace_root.as_str(),
                    snapshot,
                    project,
                    target,
                    &type_response,
                )
            })
            .collect()
    }

    fn resolve_exact_span_type_response(
        &mut self,
        workspace_root: &str,
        snapshot: &serde_json::Value,
        project: &serde_json::Value,
        target: &TsgoSpanTypeFactTargetV0,
        type_response: &serde_json::Value,
    ) -> Result<TsgoSpanTypeFactResultEntryV0, TsgoJsonRpcProviderErrorV0> {
        if let Some(value) = string_literal_type_response_value(type_response) {
            return Ok(resolved_span_type_fact(target, vec![value], 1, 1));
        }

        let flags = type_response
            .get("flags")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or_default();
        if flags & !TSGO_TYPE_FLAGS_ENUM_LITERAL != TSGO_TYPE_FLAGS_UNION {
            return Ok(refused_span_type_fact(
                target,
                TSGO_SPAN_TYPE_FACT_REASON_NON_EXACT_DOMAIN_V0,
                true,
                1,
                0,
            ));
        }
        let Some(type_id) = type_response
            .get("id")
            .filter(|handle| handle.is_string() || handle.is_number())
        else {
            return Ok(refused_span_type_fact(
                target,
                TSGO_SPAN_TYPE_FACT_REASON_MISSING_UNION_IDENTITY_V0,
                true,
                0,
                0,
            ));
        };
        let members_request =
            self.rpc_client
                .get_types_of_type_with_handles(snapshot, type_id, Some(project))?;
        let members_response = self.send_result(workspace_root, &members_request)?;
        let Some(members) = members_response.as_array() else {
            return Ok(refused_span_type_fact(
                target,
                TSGO_SPAN_TYPE_FACT_REASON_INVALID_UNION_MEMBERS_V0,
                true,
                0,
                0,
            ));
        };
        if members.len() > TSGO_EXACT_DOMAIN_MEMBER_LIMIT_V0 {
            return Ok(refused_span_type_fact(
                target,
                TSGO_SPAN_TYPE_FACT_REASON_UNION_MEMBER_LIMIT_EXCEEDED_V0,
                true,
                members.len(),
                0,
            ));
        }

        let non_nullish_members = members
            .iter()
            .filter(|member| !is_exact_domain_nullish_tsgo_type_response(member))
            .collect::<Vec<_>>();
        let values = non_nullish_members
            .iter()
            .filter_map(|member| string_literal_type_response_value(member))
            .collect::<Vec<_>>();
        if values.is_empty() || values.len() != non_nullish_members.len() {
            return Ok(refused_span_type_fact(
                target,
                TSGO_SPAN_TYPE_FACT_REASON_NON_EXACT_UNION_MEMBER_V0,
                true,
                non_nullish_members.len(),
                values.len(),
            ));
        }
        Ok(resolved_span_type_fact(
            target,
            values,
            non_nullish_members.len(),
            non_nullish_members.len(),
        ))
    }

    fn resolve_type_response(
        &mut self,
        workspace_root: &str,
        snapshot: &serde_json::Value,
        project: &serde_json::Value,
        type_response: &serde_json::Value,
    ) -> Result<TsgoResolvedTypeV0, TsgoJsonRpcProviderErrorV0> {
        if type_response
            .get("flags")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or_default()
            & !TSGO_TYPE_FLAGS_ENUM_LITERAL
            != TSGO_TYPE_FLAGS_UNION
        {
            return Ok(reduce_tsgo_type_response(type_response, &[]));
        }

        let Some(type_id) = type_response
            .get("id")
            .filter(|handle| handle.is_string() || handle.is_number())
        else {
            return Ok(unresolvable_tsgo_type());
        };
        let members_request =
            self.rpc_client
                .get_types_of_type_with_handles(snapshot, type_id, Some(project))?;
        let members_response = self.send_result(workspace_root, &members_request)?;
        let Some(members) = members_response.as_array() else {
            return Ok(unresolvable_tsgo_type());
        };

        Ok(reduce_tsgo_type_response(type_response, members))
    }

    fn release_snapshot(
        &mut self,
        workspace_root: &str,
        snapshot: &serde_json::Value,
    ) -> Result<(), TsgoJsonRpcProviderErrorV0> {
        let release_request = self.rpc_client.release_snapshot_handle(snapshot)?;
        self.send_result(workspace_root, &release_request)?;
        Ok(())
    }

    fn send_result(
        &mut self,
        workspace_root: &str,
        request: &TsgoJsonRpcOutboundRequestV0,
    ) -> Result<serde_json::Value, TsgoJsonRpcProviderErrorV0> {
        let message = self
            .transport
            .send_json_rpc_request(workspace_root, request)?
            .ok_or_else(|| TsgoJsonRpcProviderErrorV0::MissingResponse {
                method: request.method.clone(),
            })?;
        if message.get("id").and_then(serde_json::Value::as_u64) != Some(request.id) {
            return Err(TsgoJsonRpcProviderErrorV0::UnexpectedResponseId {
                method: request.method.clone(),
            });
        }
        if let Some(error) = message.get("error") {
            return Err(TsgoJsonRpcProviderErrorV0::RpcError {
                method: request.method.clone(),
                message: error
                    .get("message")
                    .and_then(serde_json::Value::as_str)
                    .map(str::to_string)
                    .unwrap_or_else(|| error.to_string()),
            });
        }
        Ok(message
            .get("result")
            .cloned()
            .unwrap_or(serde_json::Value::Null))
    }
}

fn ensure_tsgo_request_not_cancelled(
    cancellation: &dyn TsgoCancellationTokenV0,
    phase: &'static str,
) -> Result<(), TsgoJsonRpcProviderErrorV0> {
    if cancellation.is_cancelled() {
        return Err(TsgoJsonRpcProviderErrorV0::Cancelled { phase });
    }
    Ok(())
}

fn find_header_end(buffer: &[u8]) -> Option<usize> {
    buffer.windows(4).position(|window| window == b"\r\n\r\n")
}

fn has_literal_kind(response: &serde_json::Value, kind: u64) -> bool {
    // Legacy literal-only input is supported. When flags are provided they
    // disambiguate actual strings from bigint wire values serialized as text.
    response.get("flags").is_none_or(|v| {
        v.as_u64()
            .is_some_and(|flags| flags & !TSGO_TYPE_FLAGS_ENUM_LITERAL == kind)
    })
}

fn literal_type_response_value(type_response: &serde_json::Value) -> Option<String> {
    if let Some(value) = string_literal_type_response_value(type_response) {
        return Some(value);
    }
    if !has_literal_kind(type_response, TSGO_TYPE_FLAGS_NUMBER_LITERAL) {
        return None;
    }
    let n = type_response.get("value")?.as_f64()?;
    if n.fract() != 0.0 || n.abs() > 9_007_199_254_740_991.0 {
        return None;
    }
    Some((n as i64).to_string())
}

fn string_literal_type_response_value(type_response: &serde_json::Value) -> Option<String> {
    if !has_literal_kind(type_response, TSGO_TYPE_FLAGS_STRING_LITERAL) {
        return None;
    }
    type_response.get("value")?.as_str().map(str::to_string)
}

fn resolved_span_type_fact(
    target: &TsgoSpanTypeFactTargetV0,
    values: Vec<String>,
    non_nullish_member_count: usize,
    resolved_member_count: usize,
) -> TsgoSpanTypeFactResultEntryV0 {
    debug_assert_eq!(non_nullish_member_count, resolved_member_count);
    TsgoSpanTypeFactResultEntryV0::resolved(
        target.file_path.clone(),
        target.expression_id.clone(),
        TSGO_SPAN_TYPE_FACT_REASON_EXACT_FINITE_DOMAIN_V0,
        non_nullish_member_count,
        union_tsgo_type(values),
    )
}

fn refused_span_type_fact(
    target: &TsgoSpanTypeFactTargetV0,
    reason: &'static str,
    span_exact: bool,
    non_nullish_member_count: usize,
    resolved_member_count: usize,
) -> TsgoSpanTypeFactResultEntryV0 {
    TsgoSpanTypeFactResultEntryV0::refused(
        target.file_path.clone(),
        target.expression_id.clone(),
        reason,
        span_exact,
        non_nullish_member_count,
        resolved_member_count,
    )
}

struct ParsedBinaryAstSourceFile {
    source_text: String,
    source_path: String,
    source_file_id: Option<u64>,
    utf16_to_byte: Vec<Option<usize>>,
    nodes_by_end: BTreeMap<u32, Vec<(usize, u32, u32)>>,
}

impl ParsedBinaryAstSourceFile {
    fn parse(response: &serde_json::Value) -> Option<Self> {
        let encoded = response.get("data").and_then(serde_json::Value::as_str)?;
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(encoded)
            .ok()?;
        if bytes.len() < HEADER_SIZE {
            return None;
        }
        let protocol_version = bytes.get(3).copied().unwrap_or_default();
        let source_file_id = if protocol_version >= 9 {
            bytes
                .get(44..52)
                .and_then(|slice| <[u8; 8]>::try_from(slice).ok())
                .map(u64::from_le_bytes)
                .filter(|&id| id != 0)
        } else {
            None
        };
        let offset_nodes = read_u32_le(bytes.as_slice(), HEADER_OFFSET_NODES)? as usize;
        let offset_extended_data =
            read_u32_le(bytes.as_slice(), HEADER_OFFSET_EXTENDED_DATA)? as usize;
        let offset_string_table =
            read_u32_le(bytes.as_slice(), HEADER_OFFSET_STRING_TABLE)? as usize;
        let offset_string_table_offsets =
            read_u32_le(bytes.as_slice(), HEADER_OFFSET_STRING_TABLE_OFFSETS)? as usize;
        if offset_nodes >= bytes.len() || !(bytes.len() - offset_nodes).is_multiple_of(NODE_LEN) {
            return None;
        }

        let source_file_record = offset_nodes.checked_add(NODE_LEN)?;
        let source_file_data =
            read_u32_le(bytes.as_slice(), source_file_record + NODE_OFFSET_DATA)?;
        let source_file_extended = offset_extended_data
            .checked_add((source_file_data & NODE_EXTENDED_DATA_MASK) as usize)?;
        let text_index = read_u32_le(
            bytes.as_slice(),
            source_file_extended + SOURCE_FILE_EXTENDED_DATA_OFFSET_TEXT,
        )? as usize;
        let path_index = read_u32_le(
            bytes.as_slice(),
            source_file_extended + SOURCE_FILE_EXTENDED_DATA_OFFSET_PATH,
        )? as usize;
        let source_text = read_binary_ast_string(
            bytes.as_slice(),
            offset_string_table_offsets,
            offset_string_table,
            text_index,
        )?
        .to_string();
        let source_path = read_binary_ast_string(
            bytes.as_slice(),
            offset_string_table_offsets,
            offset_string_table,
            path_index,
        )?
        .to_string();

        let utf16_to_byte = build_utf16_to_byte_table(source_text.as_str());
        let mut nodes_by_end: BTreeMap<u32, Vec<(usize, u32, u32)>> = BTreeMap::new();
        for index in 2..((bytes.len() - offset_nodes) / NODE_LEN) {
            let record = offset_nodes.checked_add(index.checked_mul(NODE_LEN)?)?;
            let kind = read_u32_le(bytes.as_slice(), record + NODE_OFFSET_KIND)?;
            if kind == KIND_NODE_LIST {
                continue;
            }
            let pos = read_i32_le(bytes.as_slice(), record + NODE_OFFSET_POS)?;
            let end = read_i32_le(bytes.as_slice(), record + NODE_OFFSET_END)?;
            if pos < 0 || end < 0 {
                continue;
            }
            let bucket = nodes_by_end.entry(end as u32).or_default();
            bucket.push((index, kind, pos as u32));
        }

        Some(Self {
            source_text,
            source_path,
            source_file_id,
            utf16_to_byte,
            nodes_by_end,
        })
    }

    fn utf16_to_byte(&self, offset: u32) -> Option<usize> {
        let index = usize::try_from(offset).ok()?;
        *self.utf16_to_byte.get(index)?
    }

    fn skip_trivia_utf16(&self, start: u32, end: u32) -> Option<u32> {
        let start_byte = self.utf16_to_byte(start)?;
        let end_byte = self.utf16_to_byte(end)?;
        let mut cursor = start_byte;
        while cursor < end_byte {
            let remainder = self.source_text.get(cursor..end_byte)?;
            let character = remainder.chars().next()?;
            if character.is_whitespace() {
                cursor += character.len_utf8();
                continue;
            }
            if remainder.starts_with("//") {
                cursor = remainder
                    .find('\n')
                    .map(|offset| cursor + offset + 1)
                    .unwrap_or(end_byte);
                continue;
            }
            if remainder.starts_with("/*") {
                cursor = remainder
                    .find("*/")
                    .map(|offset| cursor + offset + 2)
                    .unwrap_or(end_byte);
                continue;
            }
            break;
        }
        let trivia_utf16 = u32::try_from(
            self.source_text
                .get(start_byte..cursor)?
                .encode_utf16()
                .count(),
        )
        .ok()?;
        start.checked_add(trivia_utf16)
    }

    fn exact_span_node_location(
        &self,
        target: &TsgoSpanTypeFactTargetV0,
        indexed_handle: bool,
    ) -> Option<String> {
        let candidates = self.nodes_by_end.get(&target.end_position)?;
        let mut exact_node = None;
        for &(index, kind, pos) in candidates {
            if self.skip_trivia_utf16(pos, target.end_position)? != target.start_position {
                continue;
            }
            if exact_node.is_some() {
                return None;
            }
            exact_node = Some((index, kind, pos));
        }
        let (index, kind, pos) = exact_node?;
        if indexed_handle {
            if let Some(source_file_id) = self.source_file_id {
                return Some(format!("{index}.#{source_file_id}"));
            }
            return Some(format!("{index}.{kind}.{}", self.source_path));
        }
        // Binary AST spans use UTF-16 offsets, while the raw location API expects byte offsets.
        let wire_pos = self.utf16_to_byte(pos)?;
        let wire_end = self.utf16_to_byte(target.end_position)?;
        Some(format!("{wire_pos}.{wire_end}.{kind}.{}", self.source_path))
    }
}

fn build_utf16_to_byte_table(source: &str) -> Vec<Option<usize>> {
    let mut table = Vec::with_capacity(source.len().saturating_add(1));
    for (byte_index, character) in source.char_indices() {
        table.push(Some(byte_index));
        if character.len_utf16() == 2 {
            table.push(None);
        }
    }
    table.push(Some(source.len()));
    table
}

#[cfg(test)]
fn exact_span_node_location(
    response: &serde_json::Value,
    target: &TsgoSpanTypeFactTargetV0,
    indexed_handle: bool,
) -> Option<String> {
    ParsedBinaryAstSourceFile::parse(response)?.exact_span_node_location(target, indexed_handle)
}

fn read_binary_ast_string(
    bytes: &[u8],
    offset_string_table_offsets: usize,
    offset_string_table: usize,
    index: usize,
) -> Option<&str> {
    let offset_slot = offset_string_table_offsets.checked_add(index.checked_mul(4)?)?;
    let start = read_u32_le(bytes, offset_slot)? as usize;
    let end = read_u32_le(bytes, offset_slot + 4)? as usize;
    let value = bytes
        .get(offset_string_table.checked_add(start)?..offset_string_table.checked_add(end)?)?;
    std::str::from_utf8(value).ok()
}

fn read_u32_le(bytes: &[u8], offset: usize) -> Option<u32> {
    Some(u32::from_le_bytes(
        bytes.get(offset..offset + 4)?.try_into().ok()?,
    ))
}

fn read_i32_le(bytes: &[u8], offset: usize) -> Option<i32> {
    Some(i32::from_le_bytes(
        bytes.get(offset..offset + 4)?.try_into().ok()?,
    ))
}

fn is_exact_domain_nullish_tsgo_type_response(type_response: &serde_json::Value) -> bool {
    matches!(
        type_response
            .get("flags")
            .and_then(serde_json::Value::as_u64),
        Some(TSGO_TYPE_FLAGS_UNDEFINED | TSGO_TYPE_FLAGS_NULL)
    ) && type_response
        .get("value")
        .is_none_or(serde_json::Value::is_null)
}

fn content_length_from_header(header: &str) -> Result<usize, TsgoJsonRpcFrameErrorV0> {
    for line in header.lines() {
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        if name.eq_ignore_ascii_case("content-length") {
            return value
                .trim()
                .parse::<usize>()
                .map_err(|_| TsgoJsonRpcFrameErrorV0::InvalidContentLength(value.to_string()));
        }
    }

    Err(TsgoJsonRpcFrameErrorV0::MissingContentLength)
}

fn request_step(
    order: usize,
    method: &'static str,
    request_count: usize,
    blocking_policy: &'static str,
) -> TsgoClientRequestStepV0 {
    TsgoClientRequestStepV0 {
        order,
        method,
        request_count,
        blocking_policy,
    }
}

#[derive(Debug)]
struct ManagedTsgoWorkspaceProcessV0 {
    config: TsgoWorkspaceProcessConfigV0,
    child: Child,
    generation: u64,
    stdout_buffer: Vec<u8>,
}

impl ManagedTsgoWorkspaceProcessV0 {
    fn spawn(config: TsgoWorkspaceProcessConfigV0, generation: u64) -> io::Result<Self> {
        let child = Command::new(config.command.command.as_str())
            .args(&config.command.args)
            .current_dir(config.command.cwd.as_str())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;

        Ok(Self {
            config,
            child,
            generation,
            stdout_buffer: Vec::new(),
        })
    }

    fn is_running(&mut self) -> io::Result<bool> {
        Ok(self.child.try_wait()?.is_none())
    }

    fn snapshot(&self, reused: bool) -> TsgoWorkspaceProcessSnapshotV0 {
        TsgoWorkspaceProcessSnapshotV0 {
            schema_version: "0",
            product: "omena-tsgo-client.workspace-process",
            workspace_root: self.config.workspace_root.clone(),
            command: self.config.command.command.clone(),
            args: self.config.command.args.clone(),
            cwd: self.config.command.cwd.clone(),
            generation: self.generation,
            process_id: Some(self.child.id()),
            running: true,
            reused,
        }
    }

    fn shutdown(&mut self) -> io::Result<()> {
        if self.child.try_wait()?.is_none() {
            self.child.kill()?;
        }
        self.child.wait()?;
        Ok(())
    }

    fn send_json_rpc_request(
        &mut self,
        request: &TsgoJsonRpcOutboundRequestV0,
    ) -> Result<Option<serde_json::Value>, TsgoJsonRpcIoErrorV0> {
        let stdin = self
            .child
            .stdin
            .as_mut()
            .ok_or(TsgoJsonRpcIoErrorV0::MissingChildStdin)?;
        write_tsgo_json_rpc_request(stdin, request)?;

        let stdout = self
            .child
            .stdout
            .as_mut()
            .ok_or(TsgoJsonRpcIoErrorV0::MissingChildStdout)?;
        read_tsgo_json_rpc_message(stdout, &mut self.stdout_buffer)
    }
}

#[cfg(test)]
mod tests {
    use super::{
        HEADER_OFFSET_EXTENDED_DATA, HEADER_OFFSET_NODES, HEADER_OFFSET_STRING_TABLE,
        HEADER_OFFSET_STRING_TABLE_OFFSETS, HEADER_SIZE, NODE_LEN, NODE_OFFSET_DATA,
        NODE_OFFSET_END, NODE_OFFSET_KIND, NODE_OFFSET_POS, ProviderUnresolvedDisciplineV0,
        TSGO_EXACT_DOMAIN_MEMBER_LIMIT_V0,
        TSGO_SPAN_TYPE_FACT_REASON_UNION_MEMBER_LIMIT_EXCEEDED_V0, TSGO_TYPE_FLAGS_ANY,
        TSGO_TYPE_FLAGS_UNDEFINED, TSGO_TYPE_FLAGS_UNION, TSGO_TYPE_ORACLE_PROVIDER_ID_V0,
        TSGO_TYPE_ORACLE_PROVIDER_KIND_V0, TSGO_UNKNOWN_PRECISION_PROVENANCE_V0,
        TsgoJsonRpcIoErrorV0, TsgoJsonRpcOutboundRequestV0, TsgoJsonRpcProviderErrorV0,
        TsgoJsonRpcProviderTransportV0, TsgoJsonRpcTypeFactProviderV0, TsgoProcessCommandV0,
        TsgoProviderRetryPolicyV0, TsgoSpanTypeFactRequestV0, TsgoSpanTypeFactTargetV0,
        TsgoTypeFactRequestV0, TsgoTypeFactRpcClientV0, TsgoTypeFactTargetV0,
        TsgoWorkspaceProcessConfigV0, TsgoWorkspaceProcessPoolV0, ValueDomainPrecisionV1,
        build_tsgo_api_args, build_tsgo_process_command, drain_tsgo_json_rpc_frames,
        encode_tsgo_json_rpc_message, encode_tsgo_json_rpc_request, exact_span_node_location,
        plan_tsgo_type_fact_collection, read_tsgo_json_rpc_message, reduce_tsgo_type_response,
        summarize_omena_tsgo_client_boundary, summarize_tsgo_json_rpc_transport,
        write_tsgo_json_rpc_request,
    };
    use base64::Engine as _;
    use serde_json::json;
    use std::{cell::Cell, collections::VecDeque, io};

    #[test]
    fn declares_long_lived_tsgo_client_boundary() {
        let summary = summarize_omena_tsgo_client_boundary();

        assert_eq!(summary.schema_version, "0");
        assert_eq!(summary.product, "omena-tsgo-client.boundary");
        assert_eq!(summary.runtime_model, "longLivedWorkspaceProcess");
        assert!(
            summary
                .request_path_policy
                .contains(&"noSyncWorkspaceFallbackOnRequestPath")
        );
        assert!(
            summary
                .ready_surfaces
                .contains(&"phase3SourceProviderExitGate")
        );
        assert!(
            summary
                .ready_surfaces
                .contains(&"persistentWorkspaceProcessPool")
        );
        assert!(
            summary
                .ready_surfaces
                .contains(&"jsonRpcContentLengthTransport")
        );
        assert!(summary.ready_surfaces.contains(&"typeFactRpcClient"));
        assert!(summary.ready_surfaces.contains(&"typeFactResultReducer"));
        assert!(summary.ready_surfaces.contains(&"recoverableBatchRetry"));
        assert!(summary.ready_surfaces.contains(&"workspaceProcessRecovery"));
        assert_eq!(summary.recovery_policy.retry_scope, "wholeTypeFactBatch");
        assert_eq!(summary.recovery_policy.max_batch_attempts, 2);
        assert!(
            summary
                .recovery_policy
                .recoverable_errors
                .contains(&"missingResponse")
        );
        assert!(
            summary
                .next_decoupling_targets
                .contains(&"sourceProviderDirectRustAdapter")
        );
        assert_eq!(
            summary.provider_capabilities.provider_id,
            TSGO_TYPE_ORACLE_PROVIDER_ID_V0
        );
        assert_eq!(
            summary.provider_capabilities.provider_kind,
            TSGO_TYPE_ORACLE_PROVIDER_KIND_V0
        );
        assert_eq!(
            summary.provider_capabilities.fallback_discipline,
            ProviderUnresolvedDisciplineV0::UnknownNotGuess
        );
        assert_eq!(
            summary.provider_capabilities.unknown_precision_value_domain,
            ValueDomainPrecisionV1::Unknown
        );
        assert_eq!(
            summary.provider_capabilities.downgrade_provenance,
            TSGO_UNKNOWN_PRECISION_PROVENANCE_V0
        );
    }

    #[test]
    fn serializes_unknown_precision_from_the_typed_value_domain_authority()
    -> Result<(), serde_json::Error> {
        let serialized = serde_json::to_value(summarize_omena_tsgo_client_boundary())?;
        let typed_unknown = serde_json::to_value(ValueDomainPrecisionV1::Unknown)?;

        assert_eq!(typed_unknown, json!("unknown"));
        assert_eq!(
            serialized["providerCapabilities"]["unknownPrecisionValueDomain"],
            typed_unknown
        );
        Ok(())
    }

    #[test]
    fn builds_tsgo_api_invocation_args() {
        assert_eq!(
            build_tsgo_api_args("/workspace", Some(2)),
            vec!["--api", "--async", "--cwd", "/workspace", "--checkers", "2"]
        );
    }

    #[test]
    fn builds_tsgo_workspace_process_command() {
        assert_eq!(
            build_tsgo_process_command("/bin/tsgo", "/workspace", Some(2)),
            TsgoProcessCommandV0 {
                command: "/bin/tsgo".to_string(),
                args: vec![
                    "--api".to_string(),
                    "--async".to_string(),
                    "--cwd".to_string(),
                    "/workspace".to_string(),
                    "--checkers".to_string(),
                    "2".to_string()
                ],
                cwd: "/workspace".to_string(),
            }
        );
    }

    #[test]
    fn summarizes_json_rpc_transport() {
        let summary = summarize_tsgo_json_rpc_transport();

        assert_eq!(summary.product, "omena-tsgo-client.json-rpc-transport");
        assert!(summary.supports_partial_reads);
    }

    #[test]
    fn encodes_tsgo_json_rpc_request_with_content_length_frame() -> Result<(), serde_json::Error> {
        let frame = encode_tsgo_json_rpc_request(
            7,
            "getTypeAtPosition",
            Some(json!({ "file": "/repo/App.tsx", "position": 12 })),
        )?;
        let frame = String::from_utf8_lossy(&frame);

        assert!(frame.starts_with("Content-Length: "));
        assert!(frame.contains("\r\n\r\n"));
        assert!(frame.contains("\"jsonrpc\":\"2.0\""));
        assert!(frame.contains("\"method\":\"getTypeAtPosition\""));
        Ok(())
    }

    #[test]
    fn drains_complete_and_partial_tsgo_json_rpc_frames() -> Result<(), Box<dyn std::error::Error>>
    {
        let first = encode_tsgo_json_rpc_message(&json!({
            "jsonrpc": "2.0",
            "id": 1,
            "result": { "snapshot": "s1" }
        }))?;
        let second = encode_tsgo_json_rpc_message(&json!({
            "jsonrpc": "2.0",
            "id": 2,
            "result": { "id": "project" }
        }))?;
        let split = second.len() / 2;
        let mut buffer = Vec::new();
        buffer.extend(first);
        buffer.extend(&second[..split]);

        let messages = drain_tsgo_json_rpc_frames(&mut buffer)?;
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].pointer("/result/snapshot"), Some(&json!("s1")));
        assert!(!buffer.is_empty());

        buffer.extend(&second[split..]);
        let messages = drain_tsgo_json_rpc_frames(&mut buffer)?;
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].pointer("/result/id"), Some(&json!("project")));
        assert!(buffer.is_empty());
        Ok(())
    }

    #[test]
    fn rejects_tsgo_json_rpc_frames_without_content_length() {
        let mut buffer = b"X-Test: 1\r\n\r\n{}".to_vec();

        let error = drain_tsgo_json_rpc_frames(&mut buffer).err();
        assert!(matches!(
            error,
            Some(super::TsgoJsonRpcFrameErrorV0::MissingContentLength)
        ));
    }

    #[test]
    fn writes_and_reads_tsgo_json_rpc_messages_over_generic_io()
    -> Result<(), Box<dyn std::error::Error>> {
        let request = encode_tsgo_json_rpc_request(1, "initialize", None)?;
        let outbound = super::TsgoJsonRpcOutboundRequestV0 {
            id: 1,
            method: "initialize".to_string(),
            frame: request,
        };
        let mut writer = Vec::new();

        write_tsgo_json_rpc_request(&mut writer, &outbound)?;

        let mut reader = std::io::Cursor::new(encode_tsgo_json_rpc_message(&json!({
            "jsonrpc": "2.0",
            "id": 1,
            "result": { "ok": true }
        }))?);
        let mut buffer = Vec::new();
        let response = read_tsgo_json_rpc_message(&mut reader, &mut buffer)?;

        assert!(String::from_utf8_lossy(&writer).contains("\"method\":\"initialize\""));
        assert_eq!(
            response.and_then(|message| message.pointer("/result/ok").cloned()),
            Some(json!(true))
        );
        Ok(())
    }

    #[test]
    fn reads_tsgo_json_rpc_message_across_multiple_io_chunks()
    -> Result<(), Box<dyn std::error::Error>> {
        let response = encode_tsgo_json_rpc_message(&json!({
            "jsonrpc": "2.0",
            "id": 1,
            "result": { "payload": "x".repeat(12_000) }
        }))?;
        let mut reader = std::io::Cursor::new(response);
        let mut buffer = Vec::new();
        let message = read_tsgo_json_rpc_message(&mut reader, &mut buffer)?;

        assert_eq!(
            message.and_then(|value| value.pointer("/result/payload").cloned()),
            Some(json!("x".repeat(12_000)))
        );
        Ok(())
    }

    #[test]
    fn type_fact_rpc_client_emits_node_compatible_requests()
    -> Result<(), Box<dyn std::error::Error>> {
        let target = TsgoTypeFactTargetV0 {
            file_path: "/repo/src/App.tsx".to_string(),
            expression_id: "expr-1".to_string(),
            position: 42,
        };
        let mut client = TsgoTypeFactRpcClientV0::default();
        let requests = vec![
            client.initialize()?,
            client.update_snapshot("/repo/tsconfig.json")?,
            client.get_default_project_for_file("snapshot-1", "/repo/src/App.tsx")?,
            client.get_type_at_position("snapshot-1", "project-1", &target)?,
            client.get_types_of_type("snapshot-1", "type-1")?,
            client.release("snapshot-1")?,
        ];

        let mut methods = Vec::new();
        let mut payloads = Vec::new();
        for request in requests {
            let mut frame = request.frame;
            let drained = drain_tsgo_json_rpc_frames(&mut frame)?;
            assert_eq!(drained.len(), 1);
            methods.push(
                drained[0]
                    .get("method")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
            );
            payloads.push(drained[0].clone());
        }

        assert_eq!(
            methods,
            vec![
                "initialize",
                "updateSnapshot",
                "getDefaultProjectForFile",
                "getTypeAtPosition",
                "getTypesOfType",
                "release",
            ]
        );
        assert_eq!(
            payloads[1].pointer("/params/openProject"),
            Some(&json!("/repo/tsconfig.json"))
        );
        assert_eq!(
            payloads[1].pointer("/params/openProjects/0"),
            Some(&json!("/repo/tsconfig.json"))
        );
        assert_eq!(payloads[3].pointer("/params/position"), Some(&json!(42)));
        assert_eq!(payloads[4].pointer("/params/type"), Some(&json!("type-1")));
        assert_eq!(
            payloads[5].pointer("/params/handle"),
            Some(&json!("snapshot-1"))
        );
        assert_eq!(
            payloads[5].pointer("/params/snapshot"),
            Some(&json!("snapshot-1"))
        );
        Ok(())
    }

    #[test]
    fn type_fact_rpc_client_preserves_numeric_wire_handles()
    -> Result<(), Box<dyn std::error::Error>> {
        let target = TsgoTypeFactTargetV0 {
            file_path: "/repo/src/App.tsx".to_string(),
            expression_id: "expr-1".to_string(),
            position: 42,
        };
        let snapshot = json!(7);
        let project = json!("project-1");
        let type_id = json!(90);
        let mut client = TsgoTypeFactRpcClientV0::default();
        let requests = [
            client.get_default_project_for_file_with_snapshot(&snapshot, "/repo/src/App.tsx")?,
            client.get_type_at_position_with_snapshot(&snapshot, &project, &target)?,
            client.get_types_of_type_with_handles(&snapshot, &type_id, Some(&project))?,
            client.release_snapshot_handle(&snapshot)?,
        ];

        let mut payloads = Vec::new();
        for request in requests {
            let mut frame = request.frame;
            let mut drained = drain_tsgo_json_rpc_frames(&mut frame)?;
            assert_eq!(drained.len(), 1);
            payloads.push(drained.remove(0));
        }

        assert_eq!(payloads[0].pointer("/params/snapshot"), Some(&snapshot));
        assert_eq!(payloads[1].pointer("/params/snapshot"), Some(&snapshot));
        assert_eq!(payloads[2].pointer("/params/snapshot"), Some(&snapshot));
        assert_eq!(payloads[2].pointer("/params/type"), Some(&type_id));
        assert_eq!(payloads[2].pointer("/params/objectId"), Some(&type_id));
        assert_eq!(
            payloads[2].pointer("/params/project"),
            Some(&json!("project-1"))
        );
        assert_eq!(payloads[3].pointer("/params/handle"), Some(&snapshot));
        assert_eq!(payloads[3].pointer("/params/snapshot"), Some(&snapshot));
        Ok(())
    }

    #[test]
    fn reduces_tsgo_literal_type_response_to_union() {
        let resolved = reduce_tsgo_type_response(&json!({ "value": "root" }), &[]);

        assert_eq!(resolved.kind, "union");
        assert_eq!(resolved.values, vec!["root"]);
    }

    #[test]
    fn reduces_numeric_literal_type_response_to_string_union() {
        let resolved = reduce_tsgo_type_response(
            &json!({ "id": "type-1", "flags": TSGO_TYPE_FLAGS_UNION }),
            &[json!({ "value": 10 }), json!({ "value": 12 })],
        );

        assert_eq!(resolved.kind, "union");
        assert_eq!(resolved.values, vec!["10", "12"]);
    }

    #[test]
    fn reduces_tsgo_union_type_response_to_deduped_union() {
        let resolved = reduce_tsgo_type_response(
            &json!({ "id": "type-1", "flags": TSGO_TYPE_FLAGS_UNION }),
            &[
                json!({ "value": "primary" }),
                json!({ "value": "secondary" }),
                json!({ "value": "primary" }),
            ],
        );

        assert_eq!(resolved.kind, "union");
        assert_eq!(resolved.values, vec!["primary", "secondary"]);
    }

    #[test]
    fn marks_non_literal_tsgo_type_response_unresolvable() {
        let resolved = reduce_tsgo_type_response(
            &json!({ "id": "type-1", "flags": TSGO_TYPE_FLAGS_UNION }),
            &[json!({ "id": "non-literal" })],
        );

        assert_eq!(resolved.kind, "unresolvable");
        assert!(resolved.values.is_empty());
    }

    #[test]
    fn rejects_partial_literals_and_invalid_wire_kinds() {
        for member in [
            json!({ "id": "non-literal" }),
            json!({ "flags": TSGO_TYPE_FLAGS_ANY }),
            json!({ "flags": TSGO_TYPE_FLAGS_ANY, "value": "spurious" }),
            json!({ "flags": 4096, "value": "123" }),
            json!({ "flags": TSGO_TYPE_FLAGS_UNION, "id": "recursive" }),
            json!({ "value": 9_007_199_254_740_993_u64 }),
        ] {
            let resolved = reduce_tsgo_type_response(
                &json!({ "flags": TSGO_TYPE_FLAGS_UNION }),
                &[
                    json!({ "flags": TSGO_TYPE_FLAGS_UNDEFINED }),
                    member,
                    json!({ "value": 10 }),
                ],
            );
            assert_eq!(resolved.kind, "unresolvable");
            assert!(resolved.values.is_empty());
        }
    }

    #[test]
    fn keeps_union_unresolvable_when_only_nullish_or_non_literal_members_remain() {
        let resolved = reduce_tsgo_type_response(
            &json!({ "id": "type-1", "flags": TSGO_TYPE_FLAGS_UNION }),
            &[
                json!({ "id": "undefined", "flags": TSGO_TYPE_FLAGS_UNDEFINED }),
                json!({ "id": "non-literal" }),
            ],
        );

        assert_eq!(resolved.kind, "unresolvable");
        assert!(resolved.values.is_empty());
    }

    #[test]
    fn json_rpc_type_fact_provider_collects_literal_and_union_facts()
    -> Result<(), Box<dyn std::error::Error>> {
        let request = TsgoTypeFactRequestV0 {
            workspace_root: "/repo".to_string(),
            config_path: "/repo/tsconfig.json".to_string(),
            targets: vec![
                TsgoTypeFactTargetV0 {
                    file_path: "/repo/src/App.tsx".to_string(),
                    expression_id: "expr-1".to_string(),
                    position: 12,
                },
                TsgoTypeFactTargetV0 {
                    file_path: "/repo/src/App.tsx".to_string(),
                    expression_id: "expr-2".to_string(),
                    position: 24,
                },
            ],
        };
        let transport = FakeTsgoTransport::new(vec![
            json!(null),
            json!({ "snapshot": "snapshot-1" }),
            json!({ "id": "project-1" }),
            json!({ "value": "primary" }),
            json!({ "id": "type-1", "flags": TSGO_TYPE_FLAGS_UNION }),
            json!([{ "value": "secondary" }, { "value": "primary" }]),
            json!(null),
        ]);
        let mut provider = TsgoJsonRpcTypeFactProviderV0::new(transport);

        let entries = provider.collect_type_facts(&request)?;
        let transport = provider.into_transport();

        assert_eq!(
            transport.methods,
            vec![
                "initialize",
                "updateSnapshot",
                "getDefaultProjectForFile",
                "getTypeAtPosition",
                "getTypeAtPosition",
                "getTypesOfType",
                "release",
            ]
        );
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].resolved_type.kind, "union");
        assert_eq!(entries[0].resolved_type.values, vec!["primary"]);
        assert_eq!(entries[1].resolved_type.kind, "union");
        assert_eq!(
            entries[1].resolved_type.values,
            vec!["primary", "secondary"]
        );
        Ok(())
    }

    #[test]
    fn exact_span_location_requires_one_matching_syntax_node() {
        let target = TsgoSpanTypeFactTargetV0::new(
            "/repo/src/App.tsx".to_string(),
            "expr-1".to_string(),
            14,
            20,
        );
        let response = binary_source_file_response(
            "const value = pick();",
            "/repo/src/App.tsx",
            &[(213, 13, 20)],
        );

        assert_eq!(
            exact_span_node_location(&response, &target, false).as_deref(),
            Some("13.20.213./repo/src/App.tsx")
        );
        assert_eq!(
            exact_span_node_location(&response, &target, true).as_deref(),
            Some("2.213./repo/src/App.tsx")
        );

        let wrong_span = TsgoSpanTypeFactTargetV0::new(
            "/repo/src/App.tsx".to_string(),
            "expr-1".to_string(),
            15,
            20,
        );
        assert_eq!(
            exact_span_node_location(&response, &wrong_span, false),
            None
        );

        let wrong_end = TsgoSpanTypeFactTargetV0::new(
            "/repo/src/App.tsx".to_string(),
            "expr-1".to_string(),
            14,
            21,
        );
        assert_eq!(exact_span_node_location(&response, &wrong_end, false), None);

        let duplicate = binary_source_file_response(
            "const value = pick();",
            "/repo/src/App.tsx",
            &[(213, 13, 20), (214, 14, 20)],
        );
        assert_eq!(exact_span_node_location(&duplicate, &target, false), None);

        let unicode_source = "// 기준\nconst value = pick();";
        let unicode_target = TsgoSpanTypeFactTargetV0::new(
            "/repo/src/App.tsx".to_string(),
            "expr-1".to_string(),
            20,
            26,
        );
        let unicode_response =
            binary_source_file_response(unicode_source, "/repo/src/App.tsx", &[(213, 19, 26)]);
        assert_eq!(
            exact_span_node_location(&unicode_response, &unicode_target, false).as_deref(),
            Some("23.30.213./repo/src/App.tsx")
        );
    }

    #[test]
    fn exact_span_type_resolution_rejects_partial_string_unions()
    -> Result<(), Box<dyn std::error::Error>> {
        let target = TsgoSpanTypeFactTargetV0::new(
            "/repo/src/App.tsx".to_string(),
            "expr-1".to_string(),
            14,
            20,
        );
        let transport = FakeTsgoTransport::new(vec![json!([
            { "value": "primary" },
            { "id": "number", "flags": TSGO_TYPE_FLAGS_ANY }
        ])]);
        let mut provider = TsgoJsonRpcTypeFactProviderV0::new(transport);

        let result = provider.resolve_exact_span_type_response(
            "/repo",
            &json!("snapshot-1"),
            &json!("project-1"),
            &target,
            &json!({ "id": "union-1", "flags": TSGO_TYPE_FLAGS_UNION }),
        )?;

        assert_eq!(result.outcome, "refused");
        assert_eq!(result.reason, "nonExactUnionMember");
        assert!(result.span_exact);
        assert_eq!(result.non_nullish_member_count, 2);
        assert_eq!(result.resolved_member_count, 1);
        assert_eq!(result.resolved_type.kind, "unresolvable");
        Ok(())
    }

    #[test]
    fn exact_span_type_resolution_caps_union_fanout() -> Result<(), Box<dyn std::error::Error>> {
        let target = TsgoSpanTypeFactTargetV0::new(
            "/repo/src/App.tsx".to_string(),
            "expr-1".to_string(),
            14,
            20,
        );
        let members = (0..=TSGO_EXACT_DOMAIN_MEMBER_LIMIT_V0)
            .map(|index| json!({ "value": format!("tone-{index}") }))
            .collect::<Vec<_>>();
        let transport = FakeTsgoTransport::new(vec![serde_json::Value::Array(members)]);
        let mut provider = TsgoJsonRpcTypeFactProviderV0::new(transport);

        let result = provider.resolve_exact_span_type_response(
            "/repo",
            &json!("snapshot-1"),
            &json!("project-1"),
            &target,
            &json!({ "id": "union-1", "flags": TSGO_TYPE_FLAGS_UNION }),
        )?;

        assert_eq!(result.outcome, "refused");
        assert_eq!(
            result.reason,
            TSGO_SPAN_TYPE_FACT_REASON_UNION_MEMBER_LIMIT_EXCEEDED_V0
        );
        assert_eq!(
            result.non_nullish_member_count,
            TSGO_EXACT_DOMAIN_MEMBER_LIMIT_V0 + 1
        );
        assert_eq!(result.resolved_member_count, 0);
        Ok(())
    }

    #[test]
    fn json_rpc_provider_resolves_exact_span_in_one_snapshot()
    -> Result<(), Box<dyn std::error::Error>> {
        let target = TsgoSpanTypeFactTargetV0::new(
            "/repo/src/App.tsx".to_string(),
            "expr-1".to_string(),
            14,
            20,
        );
        let second_target = TsgoSpanTypeFactTargetV0::new(
            "/repo/src/App.tsx".to_string(),
            "expr-2".to_string(),
            37,
            44,
        );
        let request = TsgoTypeFactRequestV0 {
            workspace_root: "/repo".to_string(),
            config_path: "/repo/tsconfig.json".to_string(),
            targets: Vec::new(),
        };
        let span_request = TsgoSpanTypeFactRequestV0::new(
            "/repo".to_string(),
            "/repo/tsconfig.json".to_string(),
            vec![target, second_target],
        );
        let transport = FakeTsgoTransport::new(vec![
            json!(null),
            json!({ "snapshot": "snapshot-1" }),
            json!({ "id": "project-1" }),
            binary_source_file_response(
                "const first = pick();\nconst second = other();",
                "/repo/src/App.tsx",
                &[(213, 13, 20), (213, 36, 44)],
            ),
            json!({ "value": "primary" }),
            json!({ "value": "secondary" }),
            json!(null),
        ]);
        let mut provider = TsgoJsonRpcTypeFactProviderV0::new(transport);

        let result = provider.collect_type_facts_with_span_targets(&request, &span_request)?;
        let transport = provider.into_transport();

        assert_eq!(
            transport.methods,
            vec![
                "initialize",
                "updateSnapshot",
                "getDefaultProjectForFile",
                "getSourceFile",
                "getTypeAtLocation",
                "getTypeAtLocation",
                "release",
            ]
        );
        assert!(result.type_fact_entries.is_empty());
        assert_eq!(result.span_type_fact_entries.len(), 2);
        assert_eq!(result.span_type_fact_entries[0].outcome, "resolved");
        assert_eq!(
            result.span_type_fact_entries[0].resolved_type.values,
            vec!["primary"]
        );
        assert_eq!(
            result.span_type_fact_entries[1].resolved_type.values,
            vec!["secondary"]
        );
        Ok(())
    }

    #[test]
    fn json_rpc_type_fact_provider_soft_skips_nullish_union_members()
    -> Result<(), Box<dyn std::error::Error>> {
        let request = TsgoTypeFactRequestV0 {
            workspace_root: "/repo".to_string(),
            config_path: "/repo/tsconfig.json".to_string(),
            targets: vec![TsgoTypeFactTargetV0 {
                file_path: "/repo/src/App.tsx".to_string(),
                expression_id: "expr-1".to_string(),
                position: 12,
            }],
        };
        let transport = FakeTsgoTransport::new(vec![
            json!(null),
            json!({ "snapshot": "snapshot-1" }),
            json!({ "id": "project-1" }),
            json!({ "id": "type-1", "flags": TSGO_TYPE_FLAGS_UNION }),
            json!([
                { "id": "undefined", "flags": TSGO_TYPE_FLAGS_UNDEFINED },
                { "value": 10 },
                { "value": 12 },
            ]),
            json!(null),
        ]);
        let mut provider = TsgoJsonRpcTypeFactProviderV0::new(transport);

        let entries = provider.collect_type_facts(&request)?;

        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].resolved_type.kind, "union");
        assert_eq!(entries[0].resolved_type.values, vec!["10", "12"]);
        Ok(())
    }

    #[test]
    fn json_rpc_type_fact_provider_returns_unresolvable_on_project_miss()
    -> Result<(), Box<dyn std::error::Error>> {
        let request = TsgoTypeFactRequestV0 {
            workspace_root: "/repo".to_string(),
            config_path: "/repo/tsconfig.json".to_string(),
            targets: vec![TsgoTypeFactTargetV0 {
                file_path: "/repo/src/App.tsx".to_string(),
                expression_id: "expr-1".to_string(),
                position: 12,
            }],
        };
        let transport = FakeTsgoTransport::new(vec![
            json!(null),
            json!({ "snapshot": "snapshot-1" }),
            json!({}),
            json!(null),
        ]);
        let mut provider = TsgoJsonRpcTypeFactProviderV0::new(transport);

        let entries = provider.collect_type_facts(&request)?;
        let transport = provider.into_transport();

        assert_eq!(
            transport.methods,
            vec![
                "initialize",
                "updateSnapshot",
                "getDefaultProjectForFile",
                "release"
            ]
        );
        assert_eq!(entries[0].resolved_type.kind, "unresolvable");
        assert!(entries[0].resolved_type.values.is_empty());
        Ok(())
    }

    #[test]
    fn json_rpc_type_fact_provider_cancels_before_type_batch_and_releases_snapshot()
    -> Result<(), Box<dyn std::error::Error>> {
        let request = TsgoTypeFactRequestV0 {
            workspace_root: "/repo".to_string(),
            config_path: "/repo/tsconfig.json".to_string(),
            targets: vec![TsgoTypeFactTargetV0 {
                file_path: "/repo/src/App.tsx".to_string(),
                expression_id: "expr-1".to_string(),
                position: 12,
            }],
        };
        let transport = FakeTsgoTransport::new(vec![
            json!(null),
            json!({ "snapshot": "snapshot-1" }),
            json!({ "id": "project-1" }),
            json!(null),
        ]);
        let cancellation = CountingCancellationToken::new(3);
        let mut provider = TsgoJsonRpcTypeFactProviderV0::new(transport);

        let error = provider
            .collect_type_facts_with_policy_and_cancellation(
                &request,
                TsgoProviderRetryPolicyV0 {
                    max_batch_attempts: 2,
                },
                &cancellation,
            )
            .err();
        let transport = provider.into_transport();

        assert!(matches!(
            error,
            Some(TsgoJsonRpcProviderErrorV0::Cancelled {
                phase: "beforeGetTypeAtPositionBatch"
            })
        ));
        assert_eq!(transport.reset_count, 0);
        assert_eq!(
            transport.methods,
            vec![
                "initialize",
                "updateSnapshot",
                "getDefaultProjectForFile",
                "release",
            ]
        );
        Ok(())
    }

    #[test]
    fn json_rpc_type_fact_provider_recovers_whole_batch_after_missing_response()
    -> Result<(), Box<dyn std::error::Error>> {
        let request = TsgoTypeFactRequestV0 {
            workspace_root: "/repo".to_string(),
            config_path: "/repo/tsconfig.json".to_string(),
            targets: vec![TsgoTypeFactTargetV0 {
                file_path: "/repo/src/App.tsx".to_string(),
                expression_id: "expr-1".to_string(),
                position: 12,
            }],
        };
        let transport = FakeTsgoTransport::new_script(vec![
            Some(json!(null)),
            None,
            Some(json!(null)),
            Some(json!({ "snapshot": "snapshot-2" })),
            Some(json!({ "id": "project-1" })),
            Some(json!({ "value": "recovered" })),
            Some(json!(null)),
        ]);
        let mut provider = TsgoJsonRpcTypeFactProviderV0::new(transport);

        let entries = provider.collect_type_facts_with_policy(
            &request,
            TsgoProviderRetryPolicyV0 {
                max_batch_attempts: 2,
            },
        )?;
        let transport = provider.into_transport();

        assert_eq!(transport.reset_count, 1);
        assert_eq!(
            transport.methods,
            vec![
                "initialize",
                "updateSnapshot",
                "initialize",
                "updateSnapshot",
                "getDefaultProjectForFile",
                "getTypeAtPosition",
                "release",
            ]
        );
        assert_eq!(entries[0].resolved_type.kind, "union");
        assert_eq!(entries[0].resolved_type.values, vec!["recovered"]);
        Ok(())
    }

    #[test]
    fn process_pool_reuses_running_workspace_process() -> io::Result<()> {
        let mut pool = TsgoWorkspaceProcessPoolV0::default();
        let config = test_process_config("reuse", 30);

        let first = pool.ensure_workspace_process(config.clone())?;
        let second = pool.ensure_workspace_process(config)?;

        assert_eq!(pool.len(), 1);
        assert!(!first.reused);
        assert!(second.reused);
        assert_eq!(first.workspace_root, second.workspace_root);
        assert_eq!(first.process_id, second.process_id);
        assert!(pool.shutdown_workspace(first.workspace_root.as_str())?);
        assert!(pool.is_empty());
        Ok(())
    }

    #[test]
    fn process_pool_restarts_when_invocation_changes() -> io::Result<()> {
        let mut pool = TsgoWorkspaceProcessPoolV0::default();
        let first_config = test_process_config("restart", 30);
        let second_config = test_process_config("restart", 29);

        let first = pool.ensure_workspace_process(first_config)?;
        let second = pool.ensure_workspace_process(second_config)?;

        assert_eq!(pool.len(), 1);
        assert!(!first.reused);
        assert!(!second.reused);
        assert_ne!(first.generation, second.generation);
        assert_ne!(first.args, second.args);
        assert!(pool.shutdown_workspace(first.workspace_root.as_str())?);
        Ok(())
    }

    #[test]
    fn process_pool_restarts_existing_workspace_for_recovery() -> io::Result<()> {
        let mut pool = TsgoWorkspaceProcessPoolV0::default();
        let config = test_process_config("recover", 30);

        let first = pool.ensure_workspace_process(config)?;
        let Some(recovered) = pool.restart_workspace_process(first.workspace_root.as_str())? else {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "expected existing workspace process to restart",
            ));
        };

        assert_eq!(pool.len(), 1);
        assert!(!recovered.reused);
        assert_eq!(first.workspace_root, recovered.workspace_root);
        assert_ne!(first.generation, recovered.generation);
        assert!(pool.shutdown_workspace(first.workspace_root.as_str())?);
        Ok(())
    }

    #[test]
    fn plans_type_fact_collection_without_request_path_blocking() {
        let request = TsgoTypeFactRequestV0 {
            workspace_root: "/repo".to_string(),
            config_path: "/repo/tsconfig.json".to_string(),
            targets: vec![
                TsgoTypeFactTargetV0 {
                    file_path: "/repo/src/App.tsx".to_string(),
                    expression_id: "expr-1".to_string(),
                    position: 12,
                },
                TsgoTypeFactTargetV0 {
                    file_path: "/repo/src/App.tsx".to_string(),
                    expression_id: "expr-2".to_string(),
                    position: 24,
                },
                TsgoTypeFactTargetV0 {
                    file_path: "/repo/src/Card.tsx".to_string(),
                    expression_id: "expr-3".to_string(),
                    position: 8,
                },
            ],
        };

        let plan = plan_tsgo_type_fact_collection(&request);

        assert_eq!(plan.product, "omena-tsgo-client.type-fact-collection-plan");
        assert_eq!(plan.target_count, 3);
        assert_eq!(plan.unique_file_count, 2);
        assert!(!plan.request_path_blocking_allowed);
        assert_eq!(plan.request_sequence.len(), 6);
        assert_eq!(plan.request_sequence[2].method, "getDefaultProjectForFile");
        assert_eq!(plan.request_sequence[2].request_count, 2);
        assert_eq!(plan.request_sequence[3].method, "getTypeAtPosition");
        assert_eq!(plan.request_sequence[3].request_count, 3);
    }

    fn binary_source_file_response(
        source: &str,
        path: &str,
        nodes: &[(u32, i32, i32)],
    ) -> serde_json::Value {
        const NODE_DATA_TYPE_EXTENDED: u32 = 0x8000_0000;
        let strings = [source.as_bytes(), path.as_bytes()];
        let string_offsets = [
            0_u32,
            source.len() as u32,
            (source.len() + path.len()) as u32,
        ];
        let offset_string_table_offsets = HEADER_SIZE;
        let offset_string_table = offset_string_table_offsets + string_offsets.len() * 4;
        let offset_extended_data = offset_string_table + source.len() + path.len();
        let offset_nodes = offset_extended_data + 12;
        let node_count = nodes.len() + 2;
        let mut bytes = vec![0_u8; offset_nodes + node_count * NODE_LEN];
        write_u32_le(
            &mut bytes,
            HEADER_OFFSET_STRING_TABLE_OFFSETS,
            offset_string_table_offsets as u32,
        );
        write_u32_le(
            &mut bytes,
            HEADER_OFFSET_STRING_TABLE,
            offset_string_table as u32,
        );
        write_u32_le(
            &mut bytes,
            HEADER_OFFSET_EXTENDED_DATA,
            offset_extended_data as u32,
        );
        write_u32_le(&mut bytes, 36, offset_extended_data as u32);
        write_u32_le(&mut bytes, HEADER_OFFSET_NODES, offset_nodes as u32);
        for (index, offset) in string_offsets.iter().enumerate() {
            write_u32_le(&mut bytes, offset_string_table_offsets + index * 4, *offset);
        }
        let mut string_cursor = offset_string_table;
        for string in strings {
            bytes[string_cursor..string_cursor + string.len()].copy_from_slice(string);
            string_cursor += string.len();
        }
        write_u32_le(&mut bytes, offset_extended_data, 0);
        write_u32_le(&mut bytes, offset_extended_data + 4, 1);
        write_u32_le(&mut bytes, offset_extended_data + 8, 1);
        let source_file = offset_nodes + NODE_LEN;
        write_u32_le(&mut bytes, source_file + NODE_OFFSET_KIND, 308);
        write_u32_le(
            &mut bytes,
            source_file + NODE_OFFSET_DATA,
            NODE_DATA_TYPE_EXTENDED,
        );
        for (index, (kind, pos, end)) in nodes.iter().enumerate() {
            let record = offset_nodes + (index + 2) * NODE_LEN;
            write_u32_le(&mut bytes, record + NODE_OFFSET_KIND, *kind);
            write_u32_le(&mut bytes, record + NODE_OFFSET_POS, *pos as u32);
            write_u32_le(&mut bytes, record + NODE_OFFSET_END, *end as u32);
        }
        json!({
            "data": base64::engine::general_purpose::STANDARD.encode(bytes),
        })
    }

    fn write_u32_le(bytes: &mut [u8], offset: usize, value: u32) {
        bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }

    fn test_process_config(label: &str, seconds: u64) -> TsgoWorkspaceProcessConfigV0 {
        let workspace_root = std::env::temp_dir()
            .join(format!("omena-tsgo-client-{label}"))
            .to_string_lossy()
            .to_string();
        let _ = std::fs::create_dir_all(workspace_root.as_str());

        TsgoWorkspaceProcessConfigV0 {
            workspace_root: workspace_root.clone(),
            command: test_process_command(workspace_root, seconds),
        }
    }

    #[cfg(not(windows))]
    fn test_process_command(cwd: String, seconds: u64) -> TsgoProcessCommandV0 {
        TsgoProcessCommandV0 {
            command: "sh".to_string(),
            args: vec!["-c".to_string(), format!("sleep {seconds}")],
            cwd,
        }
    }

    #[cfg(windows)]
    fn test_process_command(cwd: String, seconds: u64) -> TsgoProcessCommandV0 {
        TsgoProcessCommandV0 {
            command: "cmd".to_string(),
            args: vec![
                "/C".to_string(),
                format!("ping -n {seconds} 127.0.0.1 > NUL"),
            ],
            cwd,
        }
    }

    #[derive(Debug)]
    struct FakeTsgoTransport {
        responses: VecDeque<Option<serde_json::Value>>,
        methods: Vec<String>,
        reset_count: usize,
    }

    impl FakeTsgoTransport {
        fn new(responses: Vec<serde_json::Value>) -> Self {
            Self::new_script(responses.into_iter().map(Some).collect())
        }

        fn new_script(responses: Vec<Option<serde_json::Value>>) -> Self {
            Self {
                responses: VecDeque::from(responses),
                methods: Vec::new(),
                reset_count: 0,
            }
        }
    }

    impl TsgoJsonRpcProviderTransportV0 for FakeTsgoTransport {
        fn send_json_rpc_request(
            &mut self,
            _workspace_root: &str,
            request: &TsgoJsonRpcOutboundRequestV0,
        ) -> Result<Option<serde_json::Value>, TsgoJsonRpcIoErrorV0> {
            self.methods.push(request.method.clone());
            let Some(result) = self
                .responses
                .pop_front()
                .unwrap_or(Some(serde_json::Value::Null))
            else {
                return Ok(None);
            };
            Ok(Some(json!({
                "jsonrpc": "2.0",
                "id": request.id,
                "result": result,
            })))
        }

        fn recover_workspace(
            &mut self,
            _workspace_root: &str,
        ) -> Result<bool, TsgoJsonRpcIoErrorV0> {
            self.reset_count += 1;
            Ok(true)
        }
    }

    #[derive(Debug)]
    struct CountingCancellationToken {
        calls: Cell<usize>,
        cancel_on_call: usize,
    }

    impl CountingCancellationToken {
        fn new(cancel_on_call: usize) -> Self {
            Self {
                calls: Cell::new(0),
                cancel_on_call,
            }
        }
    }

    impl super::TsgoCancellationTokenV0 for CountingCancellationToken {
        fn is_cancelled(&self) -> bool {
            let next_call = self.calls.get() + 1;
            self.calls.set(next_call);
            next_call >= self.cancel_on_call
        }
    }

    #[test]
    fn falls_back_to_ts71_create_snapshot_when_update_snapshot_returns_rpc_error()
    -> Result<(), Box<dyn std::error::Error>> {
        #[derive(Debug, Default)]
        struct Ts71OnlyTransport {
            methods: Vec<String>,
        }
        impl TsgoJsonRpcProviderTransportV0 for Ts71OnlyTransport {
            fn send_json_rpc_request(
                &mut self,
                _workspace_root: &str,
                request: &TsgoJsonRpcOutboundRequestV0,
            ) -> Result<Option<serde_json::Value>, TsgoJsonRpcIoErrorV0> {
                let Self { methods } = self;
                methods.push(request.method.clone());
                let envelope = match request.method.as_str() {
                    "initialize" => json!({"jsonrpc": "2.0", "id": request.id, "result": {}}),
                    "updateSnapshot" => json!({
                        "jsonrpc": "2.0",
                        "id": request.id,
                        "error": {"code": -32602, "message": "updateSnapshot requires parent snapshot; use createSnapshot"}
                    }),
                    "createSnapshot" => {
                        json!({"jsonrpc": "2.0", "id": request.id, "result": {"snapshot": "snap-71"}})
                    }
                    "getDefaultProjectForFile" => {
                        json!({"jsonrpc": "2.0", "id": request.id, "result": {"id": "proj-71"}})
                    }
                    "getTypeAtPosition" => json!({
                        "jsonrpc": "2.0",
                        "id": request.id,
                        "result": {"flags": super::TSGO_TYPE_FLAGS_STRING_LITERAL, "value": "primary"}
                    }),
                    "release" => json!({"jsonrpc": "2.0", "id": request.id, "result": {}}),
                    other => {
                        return Err(TsgoJsonRpcIoErrorV0::Io(io::Error::other(format!(
                            "unexpected rpc method: {other}"
                        ))));
                    }
                };
                Ok(Some(envelope))
            }

            fn recover_workspace(
                &mut self,
                _workspace_root: &str,
            ) -> Result<bool, TsgoJsonRpcIoErrorV0> {
                Ok(true)
            }
        }

        let mut provider = TsgoJsonRpcTypeFactProviderV0::new(Ts71OnlyTransport::default());
        let request = TsgoTypeFactRequestV0 {
            workspace_root: "/workspace".to_string(),
            config_path: "/workspace/tsconfig.json".to_string(),
            targets: vec![TsgoTypeFactTargetV0 {
                file_path: "/workspace/src/Button.tsx".to_string(),
                expression_id: "expr-ts71".to_string(),
                position: 42,
            }],
        };
        let entries = provider
            .collect_type_facts(&request)
            .map_err(|err| format!("ts71 fallback failed: {err:?}"))?;
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].resolved_type.kind, "union");
        assert_eq!(entries[0].resolved_type.values, vec!["primary".to_string()]);
        assert_eq!(
            provider.into_transport().methods,
            vec![
                "initialize",
                "updateSnapshot",
                "createSnapshot",
                "getDefaultProjectForFile",
                "getTypeAtPosition",
                "release",
            ]
        );
        Ok(())
    }
}
