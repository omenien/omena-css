use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{BufRead, BufReader, ErrorKind, Write},
    net::{TcpListener, TcpStream},
    path::{Path, PathBuf},
    process::{Child, Command, ExitCode, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

use clap::Parser;
use omena_query::{
    OMENA_WORKSPACE_SESSION_PROTOCOL_VERSION_V0, OmenaError, OmenaErrorClassV0,
    OmenaErrorContextV0, OmenaErrorRecoverabilityV0, OmenaErrorSeverityV0,
    OmenaQueryStyleSourceInputV0, OmenaSdkDiagnosticsRequestV0, OmenaSdkExplainRequestV0,
    OmenaSdkSnapshotRequestV0, OmenaSdkWorkspaceV0, OmenaWorkspaceSessionHandshakeRequestV0,
    OmenaWorkspaceSessionHandshakeResponseV0, OmenaWorkspaceSessionOperationV0,
    OmenaWorkspaceSessionRequestV0, OmenaWorkspaceSessionResponseV0,
    negotiate_omena_workspace_session_v0, omena_workspace_session_failure_v0,
    omena_workspace_session_success_v0,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::{
    commands::{ExplainCommand, ExplainSymbolKind, FormatMode, LintProfile},
    config::find_omena_config_for_path,
    explain::resolve_explain_command,
    facts::facts_report_value,
    format::{
        build_format_report, build_format_report_from_resident_sources,
        build_format_report_with_cancel,
    },
    lint::{discover_style_paths, lint_report, lint_report_from_resident_sources},
};

const DEFAULT_IDLE_TIMEOUT_MS: u64 = 300_000;
const DEFAULT_REQUEST_DEADLINE_MS: u64 = 30_000;
const DEFAULT_MAX_RESPONSE_BYTES: u64 = 16 * 1024 * 1024;
const MAX_TRANSPORT_LINE_BYTES: usize = 16 * 1024 * 1024;
const WATCH_POLL_INTERVAL: Duration = Duration::from_millis(150);

#[derive(Debug, Parser)]
#[command(
    name = "omenad",
    about = "Host one resident Omena workspace session for local clients"
)]
pub struct OmenadArgs {
    /// File used to publish the selected loopback endpoint.
    #[arg(long)]
    endpoint_file: PathBuf,
    /// Stop after this many milliseconds without a protocol message.
    #[arg(long, default_value_t = DEFAULT_IDLE_TIMEOUT_MS)]
    idle_timeout_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenadEndpointV0 {
    pub protocol_version: String,
    pub address: String,
    pub process_id: u32,
}

pub struct OmenadClientV0 {
    stream: TcpStream,
    reader: BufReader<TcpStream>,
}

impl OmenadClientV0 {
    pub fn connect(
        endpoint: &OmenadEndpointV0,
        handshake: &OmenaWorkspaceSessionHandshakeRequestV0,
    ) -> Result<(Self, OmenaWorkspaceSessionHandshakeResponseV0), String> {
        if endpoint.protocol_version != OMENA_WORKSPACE_SESSION_PROTOCOL_VERSION_V0 {
            return Err("omenad endpoint protocol version is unsupported".to_string());
        }
        let mut stream = TcpStream::connect(endpoint.address.as_str())
            .map_err(|error| format!("failed to connect to omenad: {error}"))?;
        stream
            .set_read_timeout(Some(Duration::from_secs(30)))
            .map_err(|error| format!("failed to configure omenad client: {error}"))?;
        let reader = BufReader::new(
            stream
                .try_clone()
                .map_err(|error| format!("failed to clone omenad client stream: {error}"))?,
        );
        write_wire_value(&mut stream, handshake)?;
        let mut client = Self { stream, reader };
        let response = client.read_wire_value::<serde_json::Value>()?;
        if let Some(error) = response.get("error") {
            return Err(format!("omenad handshake failed: {error}"));
        }
        let response = serde_json::from_value(response)
            .map_err(|error| format!("failed to decode omenad handshake response: {error}"))?;
        Ok((client, response))
    }

    pub fn request(
        &mut self,
        request: &OmenaWorkspaceSessionRequestV0,
    ) -> Result<OmenaWorkspaceSessionResponseV0, String> {
        write_wire_value(&mut self.stream, request)?;
        self.read_wire_value()
    }

    fn read_wire_value<T: serde::de::DeserializeOwned>(&mut self) -> Result<T, String> {
        let mut line = String::new();
        self.reader
            .read_line(&mut line)
            .map_err(|error| format!("failed to read omenad response: {error}"))?;
        if line.is_empty() {
            return Err("omenad closed the connection without a response".to_string());
        }
        serde_json::from_str(&line).map_err(|error| {
            format!(
                "failed to decode omenad response: {error}; wire={}",
                line.trim_end()
            )
        })
    }
}

pub fn read_omenad_endpoint(path: &Path) -> Result<OmenadEndpointV0, String> {
    let source = fs::read_to_string(path)
        .map_err(|error| format!("failed to read omenad endpoint {}: {error}", path.display()))?;
    serde_json::from_str(&source).map_err(|error| {
        format!(
            "failed to decode omenad endpoint {}: {error}",
            path.display()
        )
    })
}

#[derive(Debug)]
struct ResidentWorkspaceSession {
    workspace_root: String,
    config_content_digest: Option<String>,
    workspace: OmenaSdkWorkspaceV0,
}

struct OmenadState {
    session: Mutex<Option<ResidentWorkspaceSession>>,
    cancelled_request_ids: Mutex<BTreeSet<String>>,
    in_flight_tokens: Mutex<BTreeMap<String, Arc<AtomicBool>>>,
    active_worker_count: Arc<AtomicUsize>,
    last_activity: Mutex<Instant>,
    shutdown: AtomicBool,
}

impl OmenadState {
    fn new() -> Self {
        Self {
            session: Mutex::new(None),
            cancelled_request_ids: Mutex::new(BTreeSet::new()),
            in_flight_tokens: Mutex::new(BTreeMap::new()),
            active_worker_count: Arc::new(AtomicUsize::new(0)),
            last_activity: Mutex::new(Instant::now()),
            shutdown: AtomicBool::new(false),
        }
    }

    fn touch(&self) {
        if let Ok(mut last_activity) = self.last_activity.lock() {
            *last_activity = Instant::now();
        }
    }

    fn idle_for(&self) -> Duration {
        self.last_activity
            .lock()
            .map_or(Duration::ZERO, |last_activity| last_activity.elapsed())
    }

    fn register_in_flight_token(&self, request_id: &str, cancelled: Arc<AtomicBool>) {
        if let Ok(mut tokens) = self.in_flight_tokens.lock() {
            tokens.insert(request_id.to_string(), cancelled);
        }
    }

    fn clear_in_flight_token(&self, request_id: &str) {
        if let Ok(mut tokens) = self.in_flight_tokens.lock() {
            tokens.remove(request_id);
        }
    }

    fn signal_in_flight_cancel(&self, request_id: &str) {
        if let Ok(tokens) = self.in_flight_tokens.lock()
            && let Some(token) = tokens.get(request_id)
        {
            token.store(true, Ordering::Release);
        }
    }
}

#[derive(Debug, Clone)]
struct OmenadWorkerToken {
    cancelled: Arc<AtomicBool>,
    deadline_at: Instant,
}

impl OmenadWorkerToken {
    fn new(deadline: Duration) -> Self {
        Self {
            cancelled: Arc::new(AtomicBool::new(false)),
            deadline_at: Instant::now() + deadline,
        }
    }

    fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
    }

    fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Acquire) || Instant::now() >= self.deadline_at
    }

    fn check_cancelled(&self) -> Result<(), OmenaError> {
        if self.cancelled.load(Ordering::Acquire) {
            return Err(daemon_error(
                OmenaErrorClassV0::Analysis,
                "omenad request was cancelled during execution",
                "daemon.request-cancelled",
                OmenaErrorRecoverabilityV0::Retry,
            ));
        }
        if Instant::now() >= self.deadline_at {
            return Err(daemon_error(
                OmenaErrorClassV0::Analysis,
                "omenad request exceeded its deadline",
                "daemon.deadline-exceeded",
                OmenaErrorRecoverabilityV0::Retry,
            ));
        }
        Ok(())
    }
}

const MAX_CONCURRENT_OMENAD_WORKERS: usize = 16;

struct ActiveWorkerGuard {
    active_worker_count: Arc<AtomicUsize>,
}

impl ActiveWorkerGuard {
    fn try_acquire(active_worker_count: &Arc<AtomicUsize>, max_workers: usize) -> Option<Self> {
        active_worker_count
            .try_update(Ordering::AcqRel, Ordering::Acquire, |current| {
                (current < max_workers).then_some(current + 1)
            })
            .ok()
            .map(|_| Self {
                active_worker_count: Arc::clone(active_worker_count),
            })
    }
}

impl Drop for ActiveWorkerGuard {
    fn drop(&mut self) {
        self.active_worker_count.fetch_sub(1, Ordering::AcqRel);
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct FormatRequestPayloadV0 {
    path: Option<PathBuf>,
    mode: Option<String>,
    #[serde(default)]
    use_resident_snapshot: Option<bool>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LintRequestPayloadV0 {
    root: Option<PathBuf>,
    profile: Option<String>,
    stylelint_config: Option<PathBuf>,
    #[serde(default)]
    use_resident_snapshot: Option<bool>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CheckRequestPayloadV0 {
    style_path: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CancelRequestPayloadV0 {
    request_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum OmenadCliExplainRequestV0 {
    Diagnostic {
        path: PathBuf,
        code: String,
    },
    Transform {
        path: PathBuf,
        pass_id: String,
    },
    WhyNotTreeShaken {
        path: PathBuf,
        symbol_kind: String,
        symbol: String,
        context_json: PathBuf,
    },
    Precision {
        path: PathBuf,
        variable: String,
        byte_offset: usize,
        source_language: Option<String>,
    },
    ClassSite {
        path: PathBuf,
        site_start: usize,
        site_end: usize,
        source_language: Option<String>,
    },
    Cascade {
        path: PathBuf,
        line: usize,
        character: usize,
    },
    Bundle {
        chunk: String,
    },
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OmenadCliExplainPayloadV0 {
    cli_request: OmenadCliExplainRequestV0,
}

#[derive(Debug)]
enum WatchCommandV0 {
    Check {
        path: PathBuf,
        json: bool,
    },
    Lint {
        root: Option<PathBuf>,
        profile: Option<LintProfile>,
        stylelint_config: Option<PathBuf>,
        json: bool,
    },
    Format {
        path: Option<PathBuf>,
        mode: Option<FormatMode>,
        json: bool,
    },
    Explain {
        request: OmenadCliExplainRequestV0,
        json: bool,
    },
}

struct WatchDaemonV0 {
    client: OmenadClientV0,
    snapshot_id: omena_query::OmenaWorkspaceSnapshotIdV0,
    limits: omena_query::OmenaWorkspaceSessionLimitsV0,
}

#[derive(Debug, Clone, Copy)]
struct WatchSessionSettingsV0 {
    enabled: bool,
    idle_timeout_ms: u64,
    limits: omena_query::OmenaWorkspaceSessionLimitsV0,
}

struct OmenadProcessV0 {
    child: Child,
    endpoint_file: PathBuf,
    detached: bool,
}

impl OmenadProcessV0 {
    fn detach(mut self) {
        self.detached = true;
    }
}

impl Drop for OmenadProcessV0 {
    fn drop(&mut self) {
        if !self.detached {
            let _ = self.child.kill();
            let _ = self.child.wait();
            cleanup_endpoint(self.endpoint_file.as_path());
        }
    }
}

pub(crate) fn watch_check(path: Option<PathBuf>, write: bool, json: bool) -> Result<(), String> {
    if write {
        return Err("omena check --watch does not write source files".to_string());
    }
    let path = path.ok_or_else(|| "omena check --watch requires a source path".to_string())?;
    run_watch_loop(WatchCommandV0::Check { path, json })
}

pub(crate) fn watch_lint(
    root: Option<PathBuf>,
    profile: Option<LintProfile>,
    stylelint_config: Option<PathBuf>,
    write: bool,
    json: bool,
) -> Result<(), String> {
    if write {
        return Err(
            "omena lint --watch is read-only; run a one-shot --write command explicitly"
                .to_string(),
        );
    }
    run_watch_loop(WatchCommandV0::Lint {
        root,
        profile,
        stylelint_config,
        json,
    })
}

pub(crate) fn watch_format(
    path: Option<PathBuf>,
    mode: Option<FormatMode>,
    _check: bool,
    json: bool,
) -> Result<(), String> {
    run_watch_loop(WatchCommandV0::Format { path, mode, json })
}

pub(crate) fn watch_explain(command: ExplainCommand) -> Result<(), String> {
    let (request, json) = OmenadCliExplainRequestV0::from_command(command)?;
    run_watch_loop(WatchCommandV0::Explain { request, json })
}

fn run_watch_loop(command: WatchCommandV0) -> Result<(), String> {
    let target = command.workspace_target();
    let workspace_root = workspace_root_for_target(target.as_path())?;
    let loaded_config = find_omena_config_for_path(target.as_path())?;
    let config_content_digest = loaded_config
        .as_ref()
        .map(|loaded| loaded.config_content_digest.to_string());
    let session_settings = watch_session_settings(loaded_config.as_deref())?;
    let mut style_sources = collect_style_sources(workspace_root.as_path())?;
    command.add_style_source_alias(&mut style_sources)?;
    let mut daemon = if session_settings.enabled {
        open_watch_daemon(
            workspace_root.as_path(),
            config_content_digest.as_deref(),
            style_sources.as_slice(),
            session_settings,
        )
        .map_err(|error| {
            eprintln!("warning: {error}; using direct watch execution");
            error
        })
        .ok()
    } else {
        None
    };
    let mut request_ordinal = 0_u64;

    let (route, payload) = execute_watch_command(&command, daemon.as_mut(), &mut request_ordinal)?;
    if !emit_watch_result(command.json(), route, daemon.as_ref(), payload)? {
        return Ok(());
    }

    loop {
        thread::sleep(WATCH_POLL_INTERVAL);
        let mut next_sources = collect_style_sources(workspace_root.as_path())?;
        command.add_style_source_alias(&mut next_sources)?;
        if next_sources == style_sources {
            continue;
        }
        style_sources = next_sources;

        if let Some(active_daemon) = daemon.as_mut() {
            request_ordinal = request_ordinal.saturating_add(1);
            let replacement = session_request(
                format!("watch-replace-{request_ordinal}"),
                active_daemon.snapshot_id,
                OmenaWorkspaceSessionOperationV0::ReplaceStyleSources,
                serde_json::to_value(style_sources.as_slice())
                    .map_err(|error| format!("failed to encode watched sources: {error}"))?,
                active_daemon.limits,
            );
            match active_daemon.client.request(&replacement) {
                Ok(response) if response.ok => active_daemon.snapshot_id = response.snapshot_id,
                Ok(response) => {
                    eprintln!(
                        "warning: omenad rejected a watched snapshot update: {}",
                        response
                            .error
                            .as_ref()
                            .map_or("unknown session error", |error| error.message.as_str())
                    );
                    daemon = None;
                }
                Err(error) => {
                    eprintln!("warning: omenad became unavailable: {error}");
                    daemon = None;
                }
            }
        }

        let (route, payload) =
            execute_watch_command(&command, daemon.as_mut(), &mut request_ordinal)?;
        if !emit_watch_result(command.json(), route, daemon.as_ref(), payload)? {
            return Ok(());
        }
    }
}

fn execute_watch_command(
    command: &WatchCommandV0,
    daemon: Option<&mut WatchDaemonV0>,
    request_ordinal: &mut u64,
) -> Result<(&'static str, serde_json::Value), String> {
    if let Some(daemon) = daemon {
        *request_ordinal = request_ordinal.saturating_add(1);
        let (operation, payload) = command.daemon_operation()?;
        let request = session_request(
            format!("watch-request-{request_ordinal}"),
            daemon.snapshot_id,
            operation,
            payload,
            daemon.limits,
        );
        match daemon.client.request(&request) {
            Ok(response) if response.ok => {
                return Ok((
                    "daemon",
                    response.payload.unwrap_or(serde_json::Value::Null),
                ));
            }
            Ok(response) => {
                eprintln!(
                    "warning: omenad operation failed: {}",
                    response
                        .error
                        .as_ref()
                        .map_or("unknown session error", |error| error.message.as_str())
                );
            }
            Err(error) => eprintln!("warning: omenad request failed: {error}"),
        }
    }
    Ok(("directFallback", command.direct_payload()?))
}

fn emit_watch_result(
    json: bool,
    route: &str,
    daemon: Option<&WatchDaemonV0>,
    payload: serde_json::Value,
) -> Result<bool, String> {
    let snapshot_id = daemon.map(|daemon| daemon.snapshot_id);
    let value = serde_json::json!({
        "schemaVersion": "0",
        "product": "omena-cli.watch",
        "route": route,
        "snapshotId": snapshot_id,
        "payload": payload,
    });
    let rendered = if json {
        serde_json::to_string(&value)
    } else {
        serde_json::to_string_pretty(&value)
    }
    .map_err(|error| format!("failed to render watch result: {error}"))?;
    match std::io::stdout()
        .lock()
        .write_all(format!("{rendered}\n").as_bytes())
    {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == ErrorKind::BrokenPipe => Ok(false),
        Err(error) => Err(format!("failed to write watch result: {error}")),
    }
}

fn open_watch_daemon(
    workspace_root: &Path,
    config_content_digest: Option<&str>,
    style_sources: &[OmenaQueryStyleSourceInputV0],
    settings: WatchSessionSettingsV0,
) -> Result<WatchDaemonV0, String> {
    let endpoint_file = watch_endpoint_path(workspace_root, config_content_digest);
    if endpoint_file.is_file()
        && let Ok(endpoint) = read_omenad_endpoint(endpoint_file.as_path())
    {
        let handshake = watch_handshake(
            workspace_root,
            config_content_digest,
            Vec::new(),
            settings.limits,
        );
        if let Ok((mut client, response)) = OmenadClientV0::connect(&endpoint, &handshake) {
            let replacement = session_request(
                "watch-reconnect-sync".to_string(),
                response.snapshot_id,
                OmenaWorkspaceSessionOperationV0::ReplaceStyleSources,
                serde_json::to_value(style_sources)
                    .map_err(|error| format!("failed to encode watched sources: {error}"))?,
                settings.limits,
            );
            let response = client.request(&replacement)?;
            if !response.ok {
                return Err(format!(
                    "omenad rejected reconnect synchronization: {}",
                    response
                        .error
                        .as_ref()
                        .map_or("unknown session error", |error| error.message.as_str())
                ));
            }
            return Ok(WatchDaemonV0 {
                client,
                snapshot_id: response.snapshot_id,
                limits: settings.limits,
            });
        }
        cleanup_endpoint(endpoint_file.as_path());
    }

    let mut process = spawn_watch_daemon(endpoint_file.clone(), settings.idle_timeout_ms)?;
    let endpoint = wait_for_endpoint(endpoint_file.as_path(), &mut process.child)?;
    let handshake = watch_handshake(
        workspace_root,
        config_content_digest,
        style_sources.to_vec(),
        settings.limits,
    );
    let (client, response) = OmenadClientV0::connect(&endpoint, &handshake)?;
    process.detach();
    Ok(WatchDaemonV0 {
        client,
        snapshot_id: response.snapshot_id,
        limits: settings.limits,
    })
}

fn spawn_watch_daemon(
    endpoint_file: PathBuf,
    idle_timeout_ms: u64,
) -> Result<OmenadProcessV0, String> {
    let binary = daemon_binary_path()?;
    let child = Command::new(&binary)
        .args([
            "--endpoint-file",
            endpoint_file.to_string_lossy().as_ref(),
            "--idle-timeout-ms",
            idle_timeout_ms.to_string().as_str(),
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("failed to spawn {}: {error}", binary.display()))?;
    Ok(OmenadProcessV0 {
        child,
        endpoint_file,
        detached: false,
    })
}

fn daemon_binary_path() -> Result<PathBuf, String> {
    if let Some(path) = std::env::var_os("OMENA_DAEMON_BIN") {
        return Ok(PathBuf::from(path));
    }
    let executable = std::env::current_exe()
        .map_err(|error| format!("failed to locate the current Omena executable: {error}"))?;
    let file_name = if cfg!(windows) {
        "omenad.exe"
    } else {
        "omenad"
    };
    Ok(executable.with_file_name(file_name))
}

fn wait_for_endpoint(path: &Path, child: &mut Child) -> Result<OmenadEndpointV0, String> {
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        if path.is_file() {
            return read_omenad_endpoint(path);
        }
        if let Some(status) = child
            .try_wait()
            .map_err(|error| format!("failed to inspect omenad: {error}"))?
        {
            return Err(format!(
                "omenad exited before publishing its endpoint: {status}"
            ));
        }
        thread::sleep(Duration::from_millis(10));
    }
    Err("omenad did not publish an endpoint before the startup deadline".to_string())
}

fn watch_endpoint_path(workspace_root: &Path, config_content_digest: Option<&str>) -> PathBuf {
    if let Some(path) = std::env::var_os("OMENA_DAEMON_ENDPOINT_FILE") {
        return PathBuf::from(path);
    }
    let mut digest = Sha256::new();
    digest.update(workspace_root.to_string_lossy().as_bytes());
    digest.update([0]);
    digest.update(config_content_digest.unwrap_or("<no-config>").as_bytes());
    let key = digest
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    std::env::temp_dir()
        .join("omena")
        .join(format!("omenad-{}.json", &key[..24]))
}

fn watch_handshake(
    workspace_root: &Path,
    config_content_digest: Option<&str>,
    style_sources: Vec<OmenaQueryStyleSourceInputV0>,
    limits: omena_query::OmenaWorkspaceSessionLimitsV0,
) -> OmenaWorkspaceSessionHandshakeRequestV0 {
    OmenaWorkspaceSessionHandshakeRequestV0 {
        protocol_version: OMENA_WORKSPACE_SESSION_PROTOCOL_VERSION_V0.to_string(),
        workspace_root: workspace_root.to_string_lossy().into_owned(),
        config_content_digest: config_content_digest.map(str::to_string),
        style_sources,
        limits,
    }
}

fn session_request(
    request_id: String,
    snapshot_id: omena_query::OmenaWorkspaceSnapshotIdV0,
    operation: OmenaWorkspaceSessionOperationV0,
    payload: serde_json::Value,
    limits: omena_query::OmenaWorkspaceSessionLimitsV0,
) -> OmenaWorkspaceSessionRequestV0 {
    OmenaWorkspaceSessionRequestV0 {
        request_id,
        protocol_version: OMENA_WORKSPACE_SESSION_PROTOCOL_VERSION_V0.to_string(),
        snapshot_id,
        operation,
        limits,
        payload: Some(payload),
    }
}

fn watch_session_settings(
    loaded_config: Option<&crate::config::LoadedOmenaConfig>,
) -> Result<WatchSessionSettingsV0, String> {
    let configured = loaded_config.map(|loaded| &loaded.config.workspace.session);
    let settings = WatchSessionSettingsV0 {
        enabled: configured.and_then(|config| config.enabled).unwrap_or(true),
        idle_timeout_ms: configured
            .and_then(|config| config.idle_timeout_ms)
            .unwrap_or(DEFAULT_IDLE_TIMEOUT_MS),
        limits: omena_query::OmenaWorkspaceSessionLimitsV0 {
            deadline_ms: configured
                .and_then(|config| config.request_deadline_ms)
                .unwrap_or(DEFAULT_REQUEST_DEADLINE_MS),
            max_response_bytes: configured
                .and_then(|config| config.max_response_bytes)
                .unwrap_or(DEFAULT_MAX_RESPONSE_BYTES),
        },
    };
    if settings.idle_timeout_ms == 0
        || settings.limits.deadline_ms == 0
        || settings.limits.max_response_bytes == 0
    {
        return Err("workspace session timeouts and response budget must be positive".to_string());
    }
    if settings.limits.max_response_bytes > MAX_TRANSPORT_LINE_BYTES as u64 {
        return Err(format!(
            "workspace session maxResponseBytes must not exceed {MAX_TRANSPORT_LINE_BYTES}"
        ));
    }
    Ok(settings)
}

fn workspace_root_for_target(target: &Path) -> Result<PathBuf, String> {
    let absolute = fs::canonicalize(target).map_err(|error| {
        format!(
            "failed to resolve watch target {}: {error}",
            target.display()
        )
    })?;
    if absolute.is_file() {
        return absolute
            .parent()
            .map(Path::to_path_buf)
            .ok_or_else(|| "watched source has no parent directory".to_string());
    }
    Ok(absolute)
}

fn collect_style_sources(root: &Path) -> Result<Vec<OmenaQueryStyleSourceInputV0>, String> {
    discover_style_paths(root)?
        .into_iter()
        .map(|path| {
            let source = fs::read_to_string(&path).map_err(|error| {
                format!("failed to read watched source {}: {error}", path.display())
            })?;
            Ok(OmenaQueryStyleSourceInputV0 {
                style_path: path.to_string_lossy().into_owned(),
                style_source: source,
            })
        })
        .collect()
}

impl WatchCommandV0 {
    fn json(&self) -> bool {
        match self {
            Self::Check { json, .. }
            | Self::Lint { json, .. }
            | Self::Format { json, .. }
            | Self::Explain { json, .. } => *json,
        }
    }

    fn workspace_target(&self) -> PathBuf {
        match self {
            Self::Check { path, .. } => path.clone(),
            Self::Lint { root, .. } => root.clone().unwrap_or_else(|| PathBuf::from(".")),
            Self::Format { path, .. } => path.clone().unwrap_or_else(|| PathBuf::from(".")),
            Self::Explain { request, .. } => request
                .source_path()
                .map(Path::to_path_buf)
                .unwrap_or_else(|| PathBuf::from(".")),
        }
    }

    fn add_style_source_alias(
        &self,
        style_sources: &mut Vec<OmenaQueryStyleSourceInputV0>,
    ) -> Result<(), String> {
        let path = match self {
            Self::Check { path, .. } => Some(path.clone()),
            Self::Explain { request, .. } => request.source_path().map(Path::to_path_buf),
            Self::Lint { .. } | Self::Format { .. } => None,
        };
        let Some(path) = path else {
            return Ok(());
        };
        let path_string = path.to_string_lossy().into_owned();
        if style_sources
            .iter()
            .any(|source| source.style_path == path_string)
        {
            return Ok(());
        }
        if !path.is_file()
            || !matches!(
                path.extension().and_then(|extension| extension.to_str()),
                Some("css" | "scss" | "sass" | "less")
            )
        {
            return Ok(());
        }
        let style_source = fs::read_to_string(&path).map_err(|error| {
            format!("failed to read watched source {}: {error}", path.display())
        })?;
        style_sources.push(OmenaQueryStyleSourceInputV0 {
            style_path: path_string,
            style_source,
        });
        style_sources.sort_by(|left, right| left.style_path.cmp(&right.style_path));
        Ok(())
    }

    fn daemon_operation(
        &self,
    ) -> Result<(OmenaWorkspaceSessionOperationV0, serde_json::Value), String> {
        match self {
            Self::Check { path, .. } => Ok((
                OmenaWorkspaceSessionOperationV0::Check,
                serde_json::json!({ "stylePath": path }),
            )),
            Self::Lint {
                root,
                profile,
                stylelint_config,
                ..
            } => Ok((
                OmenaWorkspaceSessionOperationV0::Lint,
                serde_json::json!({
                    "root": root,
                    "profile": profile.map(LintProfile::as_str),
                    "stylelintConfig": stylelint_config,
                }),
            )),
            Self::Format { path, mode, .. } => Ok((
                OmenaWorkspaceSessionOperationV0::Format,
                serde_json::json!({
                    "path": path,
                    "mode": mode.map(FormatMode::as_str),
                }),
            )),
            Self::Explain { request, .. } => Ok((
                OmenaWorkspaceSessionOperationV0::Explain,
                serde_json::json!({ "cliRequest": request }),
            )),
        }
    }

    fn direct_payload(&self) -> Result<serde_json::Value, String> {
        match self {
            Self::Check { path, .. } => facts_report_value(path),
            Self::Lint {
                root,
                profile,
                stylelint_config,
                ..
            } => serde_json::to_value(lint_report(
                root.clone(),
                *profile,
                stylelint_config.clone(),
            )?)
            .map_err(|error| format!("failed to serialize lint report: {error}")),
            Self::Format { path, mode, .. } => {
                serde_json::to_value(build_format_report(path.clone(), *mode, true)?)
                    .map_err(|error| format!("failed to serialize format report: {error}"))
            }
            Self::Explain { request, .. } => {
                let (response, _) = resolve_explain_command(request.clone().into_command())?;
                serde_json::to_value(response)
                    .map_err(|error| format!("failed to serialize explain response: {error}"))
            }
        }
    }
}

impl OmenadCliExplainRequestV0 {
    fn from_command(command: ExplainCommand) -> Result<(Self, bool), String> {
        Ok(match command {
            // The V0 daemon watch protocol only versions style inputs. It
            // cannot attest to changes in the source side of a usage query.
            ExplainCommand::ClassUsage { .. } => return Err("class-usage requires the source snapshot owner. Use a one-shot request or omena/explain in the editor.".to_owned()),
            ExplainCommand::Diagnostic { path, code, json } => {
                (Self::Diagnostic { path, code }, json)
            }
            ExplainCommand::Transform {
                path,
                pass_id,
                json,
            } => (Self::Transform { path, pass_id }, json),
            ExplainCommand::WhyNotTreeShaken {
                path,
                symbol_kind,
                symbol,
                context_json,
                json,
            } => (
                Self::WhyNotTreeShaken {
                    path,
                    symbol_kind: explain_symbol_kind_name(symbol_kind).to_string(),
                    symbol,
                    context_json,
                },
                json,
            ),
            ExplainCommand::Precision {
                path,
                variable,
                byte_offset,
                source_language,
                json,
            } => (
                Self::Precision {
                    path,
                    variable,
                    byte_offset,
                    source_language,
                },
                json,
            ),
            ExplainCommand::ClassSite {
                path,
                site_start,
                site_end,
                source_language,
                json,
            } => (
                Self::ClassSite {
                    path,
                    site_start,
                    site_end,
                    source_language,
                },
                json,
            ),
            ExplainCommand::Cascade {
                path,
                line,
                character,
                json,
            } => (
                Self::Cascade {
                    path,
                    line,
                    character,
                },
                json,
            ),
            ExplainCommand::Bundle { chunk, json } => (Self::Bundle { chunk }, json),
        })
    }

    fn source_path(&self) -> Option<&Path> {
        match self {
            Self::Diagnostic { path, .. }
            | Self::Transform { path, .. }
            | Self::WhyNotTreeShaken { path, .. }
            | Self::Precision { path, .. }
            | Self::ClassSite { path, .. }
            | Self::Cascade { path, .. } => Some(path),
            Self::Bundle { .. } => None,
        }
    }

    fn into_command(self) -> ExplainCommand {
        match self {
            Self::Diagnostic { path, code } => ExplainCommand::Diagnostic {
                path,
                code,
                json: true,
            },
            Self::Transform { path, pass_id } => ExplainCommand::Transform {
                path,
                pass_id,
                json: true,
            },
            Self::WhyNotTreeShaken {
                path,
                symbol_kind,
                symbol,
                context_json,
            } => ExplainCommand::WhyNotTreeShaken {
                path,
                symbol_kind: parse_explain_symbol_kind(symbol_kind.as_str()),
                symbol,
                context_json,
                json: true,
            },
            Self::Precision {
                path,
                variable,
                byte_offset,
                source_language,
            } => ExplainCommand::Precision {
                path,
                variable,
                byte_offset,
                source_language,
                json: true,
            },
            Self::ClassSite {
                path,
                site_start,
                site_end,
                source_language,
            } => ExplainCommand::ClassSite {
                path,
                site_start,
                site_end,
                source_language,
                json: true,
            },
            Self::Cascade {
                path,
                line,
                character,
            } => ExplainCommand::Cascade {
                path,
                line,
                character,
                json: true,
            },
            Self::Bundle { chunk } => ExplainCommand::Bundle { chunk, json: true },
        }
    }
}

fn explain_symbol_kind_name(kind: ExplainSymbolKind) -> &'static str {
    match kind {
        ExplainSymbolKind::Class => "class",
        ExplainSymbolKind::Keyframes => "keyframes",
        ExplainSymbolKind::Value => "value",
        ExplainSymbolKind::CustomProperty => "customProperty",
    }
}

fn parse_explain_symbol_kind(kind: &str) -> ExplainSymbolKind {
    match kind {
        "keyframes" => ExplainSymbolKind::Keyframes,
        "value" => ExplainSymbolKind::Value,
        "customProperty" => ExplainSymbolKind::CustomProperty,
        _ => ExplainSymbolKind::Class,
    }
}

pub fn run_omenad_from_env() -> ExitCode {
    match run_omenad(OmenadArgs::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

pub fn run_omenad(args: OmenadArgs) -> Result<(), String> {
    if args.idle_timeout_ms == 0 {
        return Err("omenad idle timeout must be positive".to_string());
    }
    let listener = TcpListener::bind("127.0.0.1:0")
        .map_err(|error| format!("failed to bind omenad loopback endpoint: {error}"))?;
    listener
        .set_nonblocking(true)
        .map_err(|error| format!("failed to configure omenad endpoint: {error}"))?;
    let endpoint = OmenadEndpointV0 {
        protocol_version: OMENA_WORKSPACE_SESSION_PROTOCOL_VERSION_V0.to_string(),
        address: listener
            .local_addr()
            .map_err(|error| format!("failed to read omenad endpoint: {error}"))?
            .to_string(),
        process_id: std::process::id(),
    };
    write_endpoint(args.endpoint_file.as_path(), &endpoint)?;

    let state = Arc::new(OmenadState::new());
    let idle_timeout = Duration::from_millis(args.idle_timeout_ms);
    let mut connections = Vec::new();
    while !state.shutdown.load(Ordering::Acquire) && state.idle_for() < idle_timeout {
        match listener.accept() {
            Ok((stream, _)) => {
                let state = Arc::clone(&state);
                connections.push(thread::spawn(move || serve_connection(stream, state)));
            }
            Err(error) if error.kind() == ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(10));
            }
            Err(error) => {
                state.shutdown.store(true, Ordering::Release);
                cleanup_endpoint(args.endpoint_file.as_path());
                return Err(format!("omenad accept failed: {error}"));
            }
        }
    }
    state.shutdown.store(true, Ordering::Release);
    for connection in connections {
        let _ = connection.join();
    }
    cleanup_endpoint(args.endpoint_file.as_path());
    Ok(())
}

#[expect(
    clippy::disallowed_methods,
    reason = "daemon-endpoint owner: retain atomic endpoint publication"
)]
fn write_endpoint(path: &Path, endpoint: &OmenadEndpointV0) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| {
            format!(
                "failed to create omenad endpoint directory {}: {error}",
                parent.display()
            )
        })?;
    }
    let encoded = serde_json::to_vec(endpoint)
        .map_err(|error| format!("failed to encode omenad endpoint: {error}"))?;
    let temporary = path.with_extension(format!("tmp-{}", std::process::id()));
    fs::write(&temporary, encoded).map_err(|error| {
        format!(
            "failed to write omenad endpoint {}: {error}",
            temporary.display()
        )
    })?;
    fs::rename(&temporary, path).map_err(|error| {
        format!(
            "failed to publish omenad endpoint {}: {error}",
            path.display()
        )
    })
}

#[expect(
    clippy::disallowed_methods,
    reason = "daemon-endpoint owner: remove the owned endpoint sidecar"
)]
fn cleanup_endpoint(path: &Path) {
    match fs::remove_file(path) {
        Ok(()) => {}
        Err(error) if error.kind() == ErrorKind::NotFound => {}
        Err(_) => {}
    }
}

fn serve_connection(mut stream: TcpStream, state: Arc<OmenadState>) {
    let _ = stream.set_read_timeout(Some(Duration::from_millis(100)));
    let reader_stream = match stream.try_clone() {
        Ok(stream) => stream,
        Err(_) => return,
    };
    let mut reader = BufReader::new(reader_stream);
    let mut handshaken = false;
    let mut bound_connection = false;
    let mut line = String::new();
    loop {
        if state.shutdown.load(Ordering::Acquire) {
            return;
        }
        match reader.read_line(&mut line) {
            Ok(0) => return,
            Ok(_) => {}
            Err(error) if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {
                continue;
            }
            Err(_) => return,
        }
        state.touch();
        if line.len() > MAX_TRANSPORT_LINE_BYTES {
            let _ = write_wire_value(
                &mut stream,
                &error_envelope(daemon_error(
                    OmenaErrorClassV0::Input,
                    "omenad protocol message exceeds the transport limit",
                    "daemon.message-too-large",
                    OmenaErrorRecoverabilityV0::UserAction,
                )),
            );
            return;
        }
        let message = std::mem::take(&mut line);
        let wire_shape = serde_json::from_str::<serde_json::Value>(&message).ok();
        let has_bound_version = wire_shape
            .as_ref()
            .is_some_and(|value| value.get("contractVersion").is_some());
        let has_bound_inputs = wire_shape.as_ref().is_some_and(|value| {
            value.get("snapshotBinding").is_some() || value.get("snapshotInputs").is_some()
        });
        // V0 tolerates unrelated extension fields, but a supplied snapshot claim
        // must never disappear through that permissive decoder.
        let unnegotiated_snapshot_claim = if handshaken {
            has_bound_version || has_bound_inputs
        } else {
            !has_bound_version && has_bound_inputs
        };
        if !bound_connection && unnegotiated_snapshot_claim {
            if write_wire_value(
                &mut stream,
                &error_envelope(daemon_error(
                    OmenaErrorClassV0::Input,
                    "snapshot fields require an explicitly negotiated bound session",
                    "workspace.snapshot-binding-required",
                    OmenaErrorRecoverabilityV0::UserAction,
                )),
            )
            .is_err()
                || !handshaken
            {
                return;
            }
            continue;
        }
        if !handshaken {
            if has_bound_version {
                let result =
                    serde_json::from_str::<omena_query::OmenaWorkspaceBoundHandshakeV1>(&message)
                        .map_err(|error| format!("invalid bound handshake: {error}"))
                        .and_then(|request| negotiate_bound_handshake(&state, request));
                match result {
                    Ok(response) => {
                        if write_wire_value(&mut stream, &response).is_err() {
                            return;
                        }
                        handshaken = true;
                        bound_connection = true;
                    }
                    Err(error) => {
                        let _ = write_wire_value(
                            &mut stream,
                            &error_envelope(daemon_error(
                                OmenaErrorClassV0::Workspace,
                                error,
                                "workspace.snapshot-binding-mismatch",
                                OmenaErrorRecoverabilityV0::Retry,
                            )),
                        );
                        return;
                    }
                }
                continue;
            }
            match serde_json::from_str::<OmenaWorkspaceSessionHandshakeRequestV0>(&message)
                .map_err(|error| format!("invalid omenad handshake: {error}"))
                .and_then(|request| negotiate_handshake(&state, request))
            {
                Ok(response) => {
                    if write_wire_value(&mut stream, &response).is_err() {
                        return;
                    }
                    handshaken = true;
                }
                Err(error) => {
                    let _ = write_wire_value(
                        &mut stream,
                        &error_envelope(daemon_error(
                            OmenaErrorClassV0::Workspace,
                            error,
                            "daemon.handshake-restart-required",
                            OmenaErrorRecoverabilityV0::Retry,
                        )),
                    );
                    return;
                }
            }
            continue;
        }
        if bound_connection {
            let response =
                serde_json::from_str::<omena_query::OmenaWorkspaceBoundRequestV1>(&message)
                    .map_err(serialization_error)
                    .and_then(|request| execute_bound_session_request(&state, request));
            match response {
                Ok((response, limit)) => {
                    let encoded = match serde_json::to_vec(&response) {
                        Ok(bytes) => bytes,
                        Err(_) => return,
                    };
                    if encoded.len() as u64 > limit {
                        let _ = write_wire_value(
                            &mut stream,
                            &error_envelope(daemon_error(
                                OmenaErrorClassV0::Analysis,
                                "bound response exceeds the request memory budget",
                                "daemon.response-budget-exceeded",
                                OmenaErrorRecoverabilityV0::UserAction,
                            )),
                        );
                    } else if write_wire_bytes(&mut stream, &encoded).is_err() {
                        return;
                    }
                }
                Err(error) => {
                    if write_wire_value(&mut stream, &error_envelope(error)).is_err() {
                        return;
                    }
                }
            }
            continue;
        }
        let request = match serde_json::from_str::<OmenaWorkspaceSessionRequestV0>(&message) {
            Ok(request) => request,
            Err(error) => {
                let _ = write_wire_value(
                    &mut stream,
                    &error_envelope(daemon_error(
                        OmenaErrorClassV0::Input,
                        format!("invalid omenad request: {error}"),
                        "daemon.request-parse",
                        OmenaErrorRecoverabilityV0::UserAction,
                    )),
                );
                continue;
            }
        };
        let response = execute_session_request(&state, request);
        if write_limited_response(&mut stream, response).is_err() {
            return;
        }
    }
}

fn negotiate_bound_handshake(
    state: &OmenadState,
    envelope: omena_query::OmenaWorkspaceBoundHandshakeV1,
) -> Result<omena_query::OmenaWorkspaceBoundResponseV1, String> {
    if envelope.contract_version != "1" {
        return Err("unsupported snapshot contract version".to_string());
    }
    let request = envelope.request;
    if request.config_content_digest != envelope.snapshot_inputs.settings.config_content_digest {
        return Err("handshake config and bound input config differ".to_string());
    }
    let mut session = state
        .session
        .lock()
        .map_err(|_| "workspace session lock poisoned".to_string())?;
    if let Some(current) = session.as_ref() {
        current
            .workspace
            .ensure_snapshot_binding(&envelope.snapshot_binding)
            .map_err(|error| error.to_string())?;
        if request.workspace_root != current.workspace_root
            || request.config_content_digest != current.config_content_digest
        {
            return Err("bound reconnect has a different workspace or config".to_string());
        }
        // Reconnection also validates the supplied actual corpus, not just an id.
    }
    let root = crate::paths::cli_file_uri_to_path(&request.workspace_root)
        .unwrap_or_else(|| PathBuf::from(&request.workspace_root));
    let utility = omena_query::load_omena_query_workspace_utility_class_intelligence(&root, None);
    let workspace = OmenaSdkWorkspaceV0::open_imported_snapshot(
        OmenaSdkSnapshotRequestV0 {
            workspace_root: request.workspace_root.clone(),
        },
        request.style_sources.clone(),
        envelope.snapshot_inputs,
        envelope.snapshot_binding.clone(),
        &utility,
    )
    .map_err(|error| error.to_string())?;
    let response = negotiate_omena_workspace_session_v0(&request, workspace.snapshot_id())
        .map_err(|error| error.to_string())?;
    if session.is_none() {
        *session = Some(ResidentWorkspaceSession {
            workspace_root: request.workspace_root,
            config_content_digest: request.config_content_digest,
            workspace,
        });
    }
    Ok(omena_query::OmenaWorkspaceBoundResponseV1 {
        contract_version: "1".to_string(),
        snapshot_binding: envelope.snapshot_binding,
        response: serde_json::to_value(response).map_err(|error| error.to_string())?,
    })
}

fn execute_bound_session_request(
    state: &OmenadState,
    envelope: omena_query::OmenaWorkspaceBoundRequestV1,
) -> Result<(omena_query::OmenaWorkspaceBoundResponseV1, u64), OmenaError> {
    if envelope.contract_version != "1" {
        return Err(daemon_error(
            OmenaErrorClassV0::Unsupported,
            "unsupported snapshot contract version",
            "workspace.snapshot-contract-version",
            OmenaErrorRecoverabilityV0::UserAction,
        ));
    }
    let request: OmenaWorkspaceSessionRequestV0 =
        serde_json::from_value(envelope.request).map_err(serialization_error)?;
    if request
        .payload
        .as_ref()
        .is_some_and(|payload| payload.get("cliRequest").is_some())
    {
        return Err(daemon_error(
            OmenaErrorClassV0::Unsupported,
            "this disk-backed operation has no bound snapshot adapter",
            "workspace.snapshot-operation-unavailable",
            OmenaErrorRecoverabilityV0::UserAction,
        ));
    }
    let response = execute_session_request_inner_with_binding(
        state,
        &request,
        Some(&envelope.snapshot_binding),
    )?;
    let session = state
        .session
        .lock()
        .map_err(|_| internal_lock_error("workspace session"))?;
    let current = session
        .as_ref()
        .and_then(|session| session.workspace.snapshot_binding())
        .ok_or_else(|| {
            daemon_error(
                OmenaErrorClassV0::Workspace,
                "bound session is unavailable",
                "workspace.snapshot-binding-required",
                OmenaErrorRecoverabilityV0::Retry,
            )
        })?;
    if current.snapshot_id() != response.snapshot_id {
        return Err(daemon_error(
            OmenaErrorClassV0::Workspace,
            "snapshot changed before response publication",
            "workspace.snapshot-mismatch",
            OmenaErrorRecoverabilityV0::Retry,
        ));
    }
    Ok((
        omena_query::OmenaWorkspaceBoundResponseV1 {
            contract_version: "1".to_string(),
            snapshot_binding: current.clone(),
            response: serde_json::to_value(response).map_err(serialization_error)?,
        },
        request.limits.max_response_bytes,
    ))
}

fn negotiate_handshake(
    state: &OmenadState,
    request: OmenaWorkspaceSessionHandshakeRequestV0,
) -> Result<OmenaWorkspaceSessionHandshakeResponseV0, String> {
    let mut session = state
        .session
        .lock()
        .map_err(|_| "omenad workspace session lock was poisoned".to_string())?;
    if let Some(session) = session.as_ref() {
        if request.workspace_root != session.workspace_root
            || request.config_content_digest != session.config_content_digest
        {
            return Err("omenad is pinned to a different workspace or config snapshot".to_string());
        }
        if !request.style_sources.is_empty() {
            return Err(
                "reconnecting clients must use replaceStyleSources after handshake".to_string(),
            );
        }
        return negotiate_omena_workspace_session_v0(&request, session.workspace.snapshot_id())
            .map_err(|error| error.to_string());
    }

    let workspace = OmenaSdkWorkspaceV0::open(
        OmenaSdkSnapshotRequestV0 {
            workspace_root: request.workspace_root.clone(),
        },
        request.style_sources.clone(),
    )
    .map_err(|error| error.to_string())?;
    let response = negotiate_omena_workspace_session_v0(&request, workspace.snapshot_id())
        .map_err(|error| error.to_string())?;
    *session = Some(ResidentWorkspaceSession {
        workspace_root: request.workspace_root,
        config_content_digest: request.config_content_digest,
        workspace,
    });
    Ok(response)
}

fn execute_session_request(
    state: &OmenadState,
    request: OmenaWorkspaceSessionRequestV0,
) -> (OmenaWorkspaceSessionResponseV0, u64) {
    let max_response_bytes = request.limits.max_response_bytes;
    let response = execute_session_request_inner(state, &request).unwrap_or_else(|error| {
        let snapshot_id = state
            .session
            .lock()
            .ok()
            .and_then(|session| {
                session
                    .as_ref()
                    .map(|session| session.workspace.snapshot_id())
            })
            .unwrap_or(request.snapshot_id);
        omena_workspace_session_failure_v0(request.request_id.clone(), snapshot_id, error)
    });
    (response, max_response_bytes)
}

fn execute_session_request_inner(
    state: &OmenadState,
    request: &OmenaWorkspaceSessionRequestV0,
) -> Result<OmenaWorkspaceSessionResponseV0, OmenaError> {
    execute_session_request_inner_with_binding(state, request, None)
}

fn execute_session_request_inner_with_binding(
    state: &OmenadState,
    request: &OmenaWorkspaceSessionRequestV0,
    binding: Option<&omena_query::OmenaWorkspaceSnapshotBindingV0>,
) -> Result<OmenaWorkspaceSessionResponseV0, OmenaError> {
    {
        let session = state
            .session
            .lock()
            .map_err(|_| internal_lock_error("workspace session"))?;
        if let Some(session) = session.as_ref() {
            match (session.workspace.snapshot_binding(), binding) {
                (Some(_), Some(binding)) => session.workspace.ensure_snapshot_binding(binding)?,
                (Some(_), None) | (None, Some(_)) => {
                    return Err(daemon_error(
                        OmenaErrorClassV0::Workspace,
                        "bound and legacy session requests cannot be mixed",
                        "workspace.snapshot-binding-required",
                        OmenaErrorRecoverabilityV0::Retry,
                    ));
                }
                (None, None) => {}
            }
        }
    }
    if request.protocol_version != OMENA_WORKSPACE_SESSION_PROTOCOL_VERSION_V0 {
        return Err(daemon_error(
            OmenaErrorClassV0::Unsupported,
            "omenad request protocol version does not match the session",
            "daemon.protocol-version",
            OmenaErrorRecoverabilityV0::Retry,
        ));
    }
    if request.limits.deadline_ms == 0 || request.limits.max_response_bytes == 0 {
        return Err(daemon_error(
            OmenaErrorClassV0::Input,
            "omenad request limits must be positive",
            "daemon.invalid-limits",
            OmenaErrorRecoverabilityV0::UserAction,
        ));
    }

    if request.operation == OmenaWorkspaceSessionOperationV0::Cancel {
        let payload = parse_payload::<CancelRequestPayloadV0>(request, "cancel")?;
        if let Ok(mut cancelled) = state.cancelled_request_ids.lock() {
            cancelled.insert(payload.request_id.clone());
        } else {
            return Err(internal_lock_error("cancellation"));
        }
        state.signal_in_flight_cancel(payload.request_id.as_str());
        return Ok(omena_workspace_session_success_v0(
            request.request_id.clone(),
            request.snapshot_id,
            serde_json::json!({ "cancelledRequestId": payload.request_id }),
        ));
    }

    if state
        .cancelled_request_ids
        .lock()
        .map_err(|_| internal_lock_error("cancellation"))?
        .remove(request.request_id.as_str())
    {
        return Err(daemon_error(
            OmenaErrorClassV0::Analysis,
            "omenad request was cancelled before execution",
            "daemon.request-cancelled",
            OmenaErrorRecoverabilityV0::Retry,
        ));
    }

    let mut session_guard = state
        .session
        .lock()
        .map_err(|_| internal_lock_error("workspace session"))?;
    let session = session_guard.as_mut().ok_or_else(|| {
        daemon_error(
            OmenaErrorClassV0::Workspace,
            "omenad request arrived before a workspace handshake",
            "daemon.handshake-required",
            OmenaErrorRecoverabilityV0::Retry,
        )
    })?;
    if let Some(binding) = binding {
        session.workspace.ensure_snapshot_binding(binding)?;
    }
    if request.snapshot_id != session.workspace.snapshot_id() {
        return Err(daemon_error(
            OmenaErrorClassV0::Workspace,
            "omenad request snapshot is stale",
            "workspace.snapshot-mismatch",
            OmenaErrorRecoverabilityV0::Retry,
        ));
    }

    match request.operation {
        OmenaWorkspaceSessionOperationV0::ReplaceStyleSources => {
            let replacement =
                parse_payload::<Vec<OmenaQueryStyleSourceInputV0>>(request, "replaceStyleSources")?;
            let payload =
                serde_json::to_value(session.workspace.replace_style_sources(replacement)?)
                    .map_err(serialization_error)?;
            return Ok(omena_workspace_session_success_v0(
                request.request_id.clone(),
                session.workspace.snapshot_id(),
                payload,
            ));
        }
        OmenaWorkspaceSessionOperationV0::Shutdown => {
            state.shutdown.store(true, Ordering::Release);
            return Ok(omena_workspace_session_success_v0(
                request.request_id.clone(),
                session.workspace.snapshot_id(),
                serde_json::json!({ "shutdown": true }),
            ));
        }
        OmenaWorkspaceSessionOperationV0::Cancel => {
            unreachable!("cancel is handled before locking the session")
        }
        OmenaWorkspaceSessionOperationV0::Diagnostics
        | OmenaWorkspaceSessionOperationV0::Format
        | OmenaWorkspaceSessionOperationV0::Lint
        | OmenaWorkspaceSessionOperationV0::Check
        | OmenaWorkspaceSessionOperationV0::Explain => {}
    }

    let workspace = session.workspace.clone();
    let response_snapshot_id = session.workspace.snapshot_id();
    drop(session_guard);

    let deadline = Duration::from_millis(request.limits.deadline_ms);
    let worker_token = OmenadWorkerToken::new(deadline);
    state.register_in_flight_token(
        request.request_id.as_str(),
        Arc::clone(&worker_token.cancelled),
    );
    let started_at = Instant::now();
    // Atomically reserve a bounded worker slot via CAS *before* spawning so
    // concurrent bursts can never exceed `MAX_CONCURRENT_OMENAD_WORKERS`.
    let worker_guard = loop {
        if let Some(guard) = ActiveWorkerGuard::try_acquire(
            &state.active_worker_count,
            MAX_CONCURRENT_OMENAD_WORKERS,
        ) {
            break guard;
        }
        if worker_token.is_cancelled() || started_at.elapsed() >= deadline {
            state.clear_in_flight_token(request.request_id.as_str());
            return Err(daemon_error(
                OmenaErrorClassV0::Analysis,
                "omenad request exceeded its deadline waiting for worker capacity",
                "daemon.deadline-exceeded",
                OmenaErrorRecoverabilityV0::Retry,
            ));
        }
        thread::sleep(Duration::from_millis(2));
    };
    let worker_request = request.clone();
    let worker_token_for_thread = worker_token.clone();
    let is_bound_session = binding.is_some();
    let (sender, receiver) = mpsc::sync_channel(1);
    if let Err(spawn_error) = thread::Builder::new().spawn(move || {
        let _guard = worker_guard;
        let _ = sender.send(execute_read_operation(
            workspace,
            &worker_request,
            &worker_token_for_thread,
            is_bound_session,
        ));
    }) {
        state.clear_in_flight_token(request.request_id.as_str());
        return Err(daemon_error(
            OmenaErrorClassV0::Analysis,
            format!("omenad failed to spawn worker thread: {spawn_error}"),
            "daemon.worker-spawn-failed",
            OmenaErrorRecoverabilityV0::Retry,
        ));
    }

    let result = loop {
        if state
            .cancelled_request_ids
            .lock()
            .map_err(|_| internal_lock_error("cancellation"))?
            .remove(request.request_id.as_str())
        {
            worker_token.cancel();
            break Err(daemon_error(
                OmenaErrorClassV0::Analysis,
                "omenad request was cancelled during execution",
                "daemon.request-cancelled",
                OmenaErrorRecoverabilityV0::Retry,
            ));
        }

        let elapsed = started_at.elapsed();
        if elapsed >= deadline {
            worker_token.cancel();
            break Err(daemon_error(
                OmenaErrorClassV0::Analysis,
                "omenad request exceeded its deadline",
                "daemon.deadline-exceeded",
                OmenaErrorRecoverabilityV0::Retry,
            ));
        }
        let wait = (deadline - elapsed).min(Duration::from_millis(10));
        match receiver.recv_timeout(wait) {
            Ok(result) => break result,
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                worker_token.cancel();
                break Err(daemon_error(
                    OmenaErrorClassV0::Internal,
                    "omenad request worker stopped without a response",
                    "daemon.worker-disconnected",
                    OmenaErrorRecoverabilityV0::Retry,
                ));
            }
        }
    };
    state.clear_in_flight_token(request.request_id.as_str());
    let payload = result?;

    Ok(omena_workspace_session_success_v0(
        request.request_id.clone(),
        response_snapshot_id,
        payload,
    ))
}

fn execute_read_operation(
    workspace: OmenaSdkWorkspaceV0,
    request: &OmenaWorkspaceSessionRequestV0,
    token: &OmenadWorkerToken,
    is_bound_session: bool,
) -> Result<serde_json::Value, OmenaError> {
    token.check_cancelled()?;
    let payload = match request.operation {
        OmenaWorkspaceSessionOperationV0::Diagnostics => {
            if request
                .payload
                .as_ref()
                .is_some_and(|payload| payload.get("sourcePath").is_some())
            {
                serde_json::to_value(workspace.execute_snapshot_source_diagnostics(
                    parse_payload::<omena_query::OmenaSdkSourceDiagnosticsRequestV0>(
                        request,
                        "source diagnostics",
                    )?,
                )?)
                .map_err(serialization_error)?
            } else {
                serde_json::to_value(workspace.execute_diagnostics(parse_payload::<
                    OmenaSdkDiagnosticsRequestV0,
                >(
                    request, "diagnostics"
                )?)?)
                .map_err(serialization_error)?
            }
        }
        OmenaWorkspaceSessionOperationV0::Explain => {
            if request
                .payload
                .as_ref()
                .is_some_and(|payload| payload.get("cliRequest").is_some())
            {
                let payload = parse_payload::<OmenadCliExplainPayloadV0>(request, "explain")?;
                let (response, _) = resolve_explain_command(payload.cli_request.into_command())
                    .map_err(operation_error)?;
                serde_json::to_value(response).map_err(serialization_error)?
            } else {
                serde_json::to_value(workspace.execute_explain(parse_payload::<
                    OmenaSdkExplainRequestV0,
                >(
                    request, "explain"
                )?)?)
                .map_err(serialization_error)?
            }
        }
        OmenaWorkspaceSessionOperationV0::Check => {
            let payload = parse_payload::<CheckRequestPayloadV0>(request, "check")?;
            workspace.execute_consumer_check(request.snapshot_id, payload.style_path.as_str())?
        }
        OmenaWorkspaceSessionOperationV0::Format => {
            let payload = parse_payload::<FormatRequestPayloadV0>(request, "format")?;
            let mode = parse_format_mode(payload.mode.as_deref())?;
            let prefer_resident = is_bound_session
                || payload.use_resident_snapshot.unwrap_or(false)
                || payload.path.is_none()
                || payload.path.as_ref().is_some_and(|path| !path.exists());
            let resident_sources = if prefer_resident {
                select_resident_format_sources(&workspace, payload.path.as_ref())
            } else {
                std::borrow::Cow::Borrowed(&[][..])
            };
            let format_result = if !resident_sources.is_empty() {
                let root_label = payload
                    .path
                    .as_ref()
                    .map(|path| path.to_string_lossy().into_owned())
                    .unwrap_or_else(|| workspace.snapshot().workspace_root);
                build_format_report_from_resident_sources(
                    root_label.as_str(),
                    resident_sources.as_ref(),
                    mode,
                    true,
                    &|| token.is_cancelled(),
                )
            } else {
                build_format_report_with_cancel(payload.path, mode, true, &|| token.is_cancelled())
            };
            let report = format_result.map_err(|error| {
                if token.is_cancelled() {
                    token
                        .check_cancelled()
                        .err()
                        .unwrap_or_else(|| operation_error(error))
                } else {
                    operation_error(error)
                }
            })?;
            serde_json::to_value(report).map_err(serialization_error)?
        }
        OmenaWorkspaceSessionOperationV0::Lint => {
            let payload = parse_payload::<LintRequestPayloadV0>(request, "lint")?;
            let profile = parse_lint_profile(payload.profile.as_deref())?;
            let prefer_resident = is_bound_session
                || payload.use_resident_snapshot.unwrap_or(false)
                || payload.root.is_none()
                || payload.root.as_ref().is_some_and(|path| !path.exists());
            let resident_sources = if prefer_resident && payload.stylelint_config.is_none() {
                select_resident_format_sources(&workspace, payload.root.as_ref())
            } else {
                std::borrow::Cow::Borrowed(&[][..])
            };
            let lint_result = if !resident_sources.is_empty() {
                let root_label = payload
                    .root
                    .as_ref()
                    .map(|path| path.to_string_lossy().into_owned())
                    .unwrap_or_else(|| workspace.snapshot().workspace_root);
                lint_report_from_resident_sources(
                    &workspace,
                    root_label.as_str(),
                    resident_sources.as_ref(),
                    profile,
                    &|| token.is_cancelled(),
                )
            } else {
                lint_report(payload.root, profile, payload.stylelint_config)
            };
            let report = lint_result.map_err(|error| {
                if token.is_cancelled() {
                    token
                        .check_cancelled()
                        .err()
                        .unwrap_or_else(|| operation_error(error))
                } else {
                    operation_error(error)
                }
            })?;
            serde_json::to_value(report).map_err(serialization_error)?
        }
        OmenaWorkspaceSessionOperationV0::ReplaceStyleSources
        | OmenaWorkspaceSessionOperationV0::Cancel
        | OmenaWorkspaceSessionOperationV0::Shutdown => {
            return Err(daemon_error(
                OmenaErrorClassV0::Internal,
                "mutable omenad operation reached the read-only worker",
                "daemon.invalid-worker-operation",
                OmenaErrorRecoverabilityV0::NotRecoverable,
            ));
        }
    };
    token.check_cancelled()?;
    Ok(payload)
}

fn select_resident_format_sources<'a>(
    workspace: &'a OmenaSdkWorkspaceV0,
    requested_path: Option<&PathBuf>,
) -> std::borrow::Cow<'a, [OmenaQueryStyleSourceInputV0]> {
    use std::borrow::Cow;
    let all = workspace.resident_style_inputs();
    let Some(requested) = requested_path else {
        return Cow::Borrowed(all);
    };
    let selected =
        |entry: &OmenaQueryStyleSourceInputV0| Path::new(&entry.style_path).starts_with(requested);
    let Some(first) = all.iter().position(selected) else {
        return Cow::Borrowed(&[]);
    };
    let end = first
        + all[first..]
            .iter()
            .take_while(|item| selected(item))
            .count();
    if all[end..].iter().any(selected) {
        return Cow::Owned(all.iter().filter(|item| selected(item)).cloned().collect());
    }
    Cow::Borrowed(&all[first..end])
}

fn parse_payload<T: serde::de::DeserializeOwned>(
    request: &OmenaWorkspaceSessionRequestV0,
    operation: &str,
) -> Result<T, OmenaError> {
    serde_json::from_value(request.payload.clone().unwrap_or(serde_json::Value::Null)).map_err(
        |error| {
            daemon_error(
                OmenaErrorClassV0::Input,
                format!("invalid {operation} payload: {error}"),
                "daemon.invalid-payload",
                OmenaErrorRecoverabilityV0::UserAction,
            )
        },
    )
}

fn parse_format_mode(mode: Option<&str>) -> Result<Option<FormatMode>, OmenaError> {
    match mode {
        None => Ok(None),
        Some("pretty") => Ok(Some(FormatMode::Pretty)),
        Some("stable") => Ok(Some(FormatMode::Stable)),
        Some(mode) => Err(daemon_error(
            OmenaErrorClassV0::Input,
            format!("unsupported format mode {mode:?}"),
            "daemon.invalid-format-mode",
            OmenaErrorRecoverabilityV0::UserAction,
        )),
    }
}

fn parse_lint_profile(profile: Option<&str>) -> Result<Option<LintProfile>, OmenaError> {
    match profile {
        None => Ok(None),
        Some("recommended") => Ok(Some(LintProfile::Recommended)),
        Some("strict") => Ok(Some(LintProfile::Strict)),
        Some(profile) => Err(daemon_error(
            OmenaErrorClassV0::Input,
            format!("unsupported lint profile {profile:?}"),
            "daemon.invalid-lint-profile",
            OmenaErrorRecoverabilityV0::UserAction,
        )),
    }
}

fn write_limited_response(
    stream: &mut TcpStream,
    response: (OmenaWorkspaceSessionResponseV0, u64),
) -> Result<(), String> {
    let (response, max_response_bytes) = response;
    let encoded = serde_json::to_vec(&response)
        .map_err(|error| format!("failed to encode omenad response: {error}"))?;
    if u64::try_from(encoded.len()).unwrap_or(u64::MAX) <= max_response_bytes {
        return write_wire_bytes(stream, encoded.as_slice());
    }
    let limited = omena_workspace_session_failure_v0(
        response.request_id,
        response.snapshot_id,
        daemon_error(
            OmenaErrorClassV0::Analysis,
            "omenad response exceeds the request memory budget",
            "daemon.response-budget-exceeded",
            OmenaErrorRecoverabilityV0::UserAction,
        ),
    );
    write_wire_value(stream, &limited)
}

fn write_wire_value<T: Serialize>(stream: &mut TcpStream, value: &T) -> Result<(), String> {
    let encoded = serde_json::to_vec(value)
        .map_err(|error| format!("failed to encode omenad protocol value: {error}"))?;
    write_wire_bytes(stream, encoded.as_slice())
}

fn write_wire_bytes(stream: &mut TcpStream, encoded: &[u8]) -> Result<(), String> {
    stream
        .write_all(encoded)
        .and_then(|_| stream.write_all(b"\n"))
        .and_then(|_| stream.flush())
        .map_err(|error| format!("failed to write omenad protocol response: {error}"))
}

fn error_envelope(error: OmenaError) -> serde_json::Value {
    serde_json::json!({ "error": error })
}

fn operation_error(message: String) -> OmenaError {
    daemon_error(
        OmenaErrorClassV0::Analysis,
        message,
        "daemon.operation-failed",
        OmenaErrorRecoverabilityV0::UserAction,
    )
}

fn serialization_error(error: serde_json::Error) -> OmenaError {
    daemon_error(
        OmenaErrorClassV0::Internal,
        format!("failed to serialize omenad operation response: {error}"),
        "daemon.response-serialization",
        OmenaErrorRecoverabilityV0::Retry,
    )
}

fn internal_lock_error(lock: &str) -> OmenaError {
    daemon_error(
        OmenaErrorClassV0::Internal,
        format!("omenad {lock} lock was poisoned"),
        "daemon.lock-poisoned",
        OmenaErrorRecoverabilityV0::Retry,
    )
}

fn daemon_error(
    class: OmenaErrorClassV0,
    message: impl Into<String>,
    code: &str,
    recoverability: OmenaErrorRecoverabilityV0,
) -> OmenaError {
    OmenaError::new(
        class,
        message,
        OmenaErrorContextV0 {
            code: code.to_string(),
            severity: OmenaErrorSeverityV0::Error,
            recoverability,
            evidence: Vec::new(),
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn read_value(reader: &mut BufReader<TcpStream>) -> Result<serde_json::Value, String> {
        let mut line = String::new();
        reader.read_line(&mut line).map_err(|e| e.to_string())?;
        serde_json::from_str(&line).map_err(|e| e.to_string())
    }

    fn record_tcp_fixture(name: &str, value: &serde_json::Value) -> Result<(), String> {
        if let Some(directory) = std::env::var_os("OMENA_WORKSPACE_SNAPSHOT_TEST_RECEIPTS") {
            let file = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(std::path::PathBuf::from(directory).join(name))
                .map_err(|error| error.to_string())?;
            serde_json::to_writer_pretty(file, value).map_err(|error| error.to_string())?;
        }
        Ok(())
    }

    #[test]
    fn legacy_tcp_envelopes_refuse_snapshot_fields_without_downgrade() -> Result<(), String> {
        let clean_handshake = serde_json::json!({
            "protocolVersion":"0", "workspaceRoot":"file:///snapshot-legacy-tcp",
            "styleSources":[{"stylePath":"file:///snapshot-legacy-tcp/card.css",
                "styleSource":".card { color: red; }"}],
            "limits":{"deadlineMs":30000,"maxResponseBytes":1048576},
            "unrelatedExtension":"V0 compatibility control",
        });
        for field in ["snapshotBinding", "snapshotInputs"] {
            let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
            let address = listener.local_addr().map_err(|e| e.to_string())?;
            let state = Arc::new(OmenadState::new());
            let server_state = state.clone();
            let server = thread::spawn(move || {
                for _ in 0..2 {
                    let (stream, _) = listener.accept().map_err(|e| e.to_string())?;
                    serve_connection(stream, server_state.clone());
                }
                Ok::<_, String>(())
            });
            let mut mixed = clean_handshake.clone();
            mixed[field] = serde_json::json!({"inputCommitment":"must-not-be-ignored"});
            let mut client = TcpStream::connect(address).map_err(|e| e.to_string())?;
            client
                .set_read_timeout(Some(Duration::from_secs(3)))
                .map_err(|e| e.to_string())?;
            let mut reader = BufReader::new(client.try_clone().map_err(|e| e.to_string())?);
            write_wire_value(&mut client, &mixed)?;
            let mixed_handshake_response = read_value(&mut reader)?;
            drop(reader);
            drop(client);
            record_tcp_fixture(
                &format!("mixed-handshake-{field}.json"),
                &serde_json::json!({
                    "request":mixed, "response":mixed_handshake_response,
                }),
            )?;
            if mixed_handshake_response["error"]["context"]["code"]
                != "workspace.snapshot-binding-required"
            {
                // Wake the second accept and join before the counterfactual
                // assertion. An accidentally admitted handshake must not turn
                // into a later EOF failure or leave a blocked server thread.
                state.shutdown.store(true, Ordering::Release);
                drop(TcpStream::connect(address).map_err(|error| error.to_string())?);
                server
                    .join()
                    .map_err(|_| "TCP server panicked".to_string())??;
                assert_eq!(
                    mixed_handshake_response["error"]["context"]["code"],
                    "workspace.snapshot-binding-required",
                    "actual TCP mixed handshake must refuse: {mixed_handshake_response}"
                );
                return Ok(());
            }

            let mut client = TcpStream::connect(address).map_err(|e| e.to_string())?;
            client
                .set_read_timeout(Some(Duration::from_secs(3)))
                .map_err(|e| e.to_string())?;
            let mut reader = BufReader::new(client.try_clone().map_err(|e| e.to_string())?);
            write_wire_value(&mut client, &clean_handshake)?;
            let handshake = read_value(&mut reader)?;
            let clean_request = serde_json::json!({
                "protocolVersion":"0", "requestId":"legacy-normal",
                "snapshotId":handshake["snapshotId"], "operation":"diagnostics",
                "limits":clean_handshake["limits"],
                "payload":{"snapshotId":handshake["snapshotId"],
                    "stylePath":"file:///snapshot-legacy-tcp/card.css", "styleSource":".card { color: red; }"},
            });
            write_wire_value(&mut client, &clean_request)?;
            let normal = read_value(&mut reader)?;
            let mut mixed_request = clean_request.clone();
            mixed_request[field] = mixed[field].clone();
            write_wire_value(&mut client, &mixed_request)?;
            let refused = read_value(&mut reader)?;
            let mut unnegotiated_version = clean_request.clone();
            unnegotiated_version["contractVersion"] = serde_json::json!("1");
            write_wire_value(&mut client, &unnegotiated_version)?;
            let version_refused = read_value(&mut reader)?;
            write_wire_value(&mut client, &clean_request)?;
            let restored_normal = read_value(&mut reader)?;
            state.shutdown.store(true, Ordering::Release);
            drop(reader);
            drop(client);
            server
                .join()
                .map_err(|_| "TCP server panicked".to_string())??;

            record_tcp_fixture(
                &format!("legacy-controls-{field}.json"),
                &serde_json::json!({
                    "handshakeRequest":clean_handshake, "handshakeResponse":handshake,
                    "normalRequest":clean_request, "normalResponse":normal,
                    "mixedRequest":mixed_request, "mixedResponse":refused,
                    "unnegotiatedRequest":unnegotiated_version, "unnegotiatedResponse":version_refused,
                    "restoredNormalResponse":restored_normal,
                }),
            )?;
            for response in [mixed_handshake_response, refused, version_refused] {
                assert_eq!(
                    response["error"]["context"]["code"], "workspace.snapshot-binding-required",
                    "{response}"
                );
            }
            assert!(normal.get("error").is_none(), "{normal}");
            assert_eq!(normal["payload"]["summary"]["classSelectorCount"], 1);
            assert_eq!(restored_normal, normal);
        }
        Ok(())
    }

    #[test]
    fn bound_source_diagnostics_and_current_owner_mutation_cross_actual_tcp() -> Result<(), String>
    {
        let root = "file:///snapshot-tcp-workspace";
        let styles = vec![OmenaQueryStyleSourceInputV0 {
            style_path: format!("{root}/card.module.css"),
            style_source: ".card { color: red; }".to_string(),
        }];
        let transfer = omena_query::OmenaWorkspaceSnapshotTransferV0 {
            sources: vec![omena_query::OmenaWorkspaceSnapshotSourceV0 {
                source_path: format!("{root}/App.tsx"),
                source_source: "export const App = () => <div className=\"card\" />;".to_string(),
                language_id: "typescriptreact".to_string(),
                provider_inputs: None,
            }],
            package_manifests: Vec::new(),
            resolution_inputs: Default::default(),
            settings: Default::default(),
            source_corpus_complete: false,
        };
        let utility = omena_query::OmenaQueryUtilityClassIntelligenceReportV0::default();
        let documents = omena_query::reconstruct_omena_workspace_snapshot_sources_v0(
            root,
            &transfer.sources,
            &styles,
            &transfer.resolution_inputs,
            &utility,
        )
        .map_err(|e| e.to_string())?;
        let languages = transfer
            .sources
            .iter()
            .map(|source| (source.source_path.clone(), source.language_id.clone()))
            .collect();
        let mut issuer = omena_query::OmenaWorkspaceSnapshotPublisherV0::default();
        let binding = issuer
            .publish(
                omena_query::OmenaWorkspaceSnapshotInputsV0 {
                    workspace_root: root,
                    style_sources: &styles,
                    source_documents: &documents,
                    source_language_ids: &languages,
                    source_provider_inputs: &BTreeMap::new(),
                    package_manifests: &[],
                    external_sifs: &[],
                    external_sif_trust_records: &BTreeMap::new(),
                    external_sif_resolution_edges: &[],
                    resolution_inputs: &transfer.resolution_inputs,
                    settings: &transfer.settings,
                    source_corpus_complete: false,
                },
                omena_query::OmenaWorkspaceSnapshotIdV0::from_revision(
                    omena_query::IncrementalRevisionV0 { value: 7 },
                ),
            )
            .map_err(|e| e.to_string())?;
        let expected_workspace = OmenaSdkWorkspaceV0::open_imported_snapshot(
            OmenaSdkSnapshotRequestV0 {
                workspace_root: root.to_string(),
            },
            styles.clone(),
            transfer.clone(),
            binding.clone(),
            &utility,
        )
        .map_err(|e| e.to_string())?;
        let source_request = omena_query::OmenaSdkSourceDiagnosticsRequestV0 {
            snapshot_id: binding.snapshot_id(),
            source_path: transfer.sources[0].source_path.clone(),
        };
        let expected = serde_json::to_value(
            expected_workspace
                .execute_snapshot_source_diagnostics(source_request.clone())
                .map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
        let address = listener.local_addr().map_err(|e| e.to_string())?;
        let state = Arc::new(OmenadState::new());
        let server_state = state.clone();
        let server = thread::spawn(move || {
            let (stream, _) = listener.accept().map_err(|e| e.to_string())?;
            serve_connection(stream, server_state);
            Ok::<_, String>(())
        });
        let mut client = TcpStream::connect(address).map_err(|e| e.to_string())?;
        client
            .set_read_timeout(Some(Duration::from_secs(3)))
            .map_err(|e| e.to_string())?;
        let mut reader = BufReader::new(client.try_clone().map_err(|e| e.to_string())?);
        let limits = omena_query::OmenaWorkspaceSessionLimitsV0 {
            deadline_ms: 30_000,
            max_response_bytes: 16 * 1024 * 1024,
        };
        write_wire_value(
            &mut client,
            &omena_query::OmenaWorkspaceBoundHandshakeV1 {
                contract_version: "1".to_string(),
                snapshot_binding: binding.clone(),
                snapshot_inputs: transfer,
                request: OmenaWorkspaceSessionHandshakeRequestV0 {
                    protocol_version: "0".to_string(),
                    workspace_root: root.to_string(),
                    config_content_digest: None,
                    style_sources: styles.clone(),
                    limits,
                },
            },
        )?;
        let handshake = read_value(&mut reader)?;
        assert_eq!(
            handshake["snapshotBinding"],
            serde_json::to_value(&binding).map_err(|e| e.to_string())?
        );
        let request = OmenaWorkspaceSessionRequestV0 {
            request_id: "source".to_string(),
            protocol_version: "0".to_string(),
            snapshot_id: binding.snapshot_id(),
            operation: OmenaWorkspaceSessionOperationV0::Diagnostics,
            limits,
            payload: Some(serde_json::to_value(source_request).map_err(|e| e.to_string())?),
        };
        // A valid V1 session cannot be downgraded by a later clean V0 shape.
        write_wire_value(&mut client, &request)?;
        let legacy_in_bound = read_value(&mut reader)?;
        assert!(legacy_in_bound.get("error").is_some(), "{legacy_in_bound}");
        write_wire_value(
            &mut client,
            &omena_query::OmenaWorkspaceBoundRequestV1 {
                contract_version: "1".to_string(),
                snapshot_binding: binding.clone(),
                request: serde_json::to_value(&request).map_err(|e| e.to_string())?,
            },
        )?;
        let response = read_value(&mut reader)?;
        assert_eq!(response["response"]["payload"], expected);
        let mut replacement = styles;
        replacement[0].style_source = ".card { color: blue; }".to_string();
        let mutation = OmenaWorkspaceSessionRequestV0 {
            request_id: "replace".to_string(),
            protocol_version: "0".to_string(),
            snapshot_id: binding.snapshot_id(),
            operation: OmenaWorkspaceSessionOperationV0::ReplaceStyleSources,
            limits,
            payload: Some(serde_json::to_value(replacement).map_err(|e| e.to_string())?),
        };
        write_wire_value(
            &mut client,
            &omena_query::OmenaWorkspaceBoundRequestV1 {
                contract_version: "1".to_string(),
                snapshot_binding: binding.clone(),
                request: serde_json::to_value(mutation).map_err(|e| e.to_string())?,
            },
        )?;
        let response = read_value(&mut reader)?;
        assert_eq!(response["snapshotBinding"]["snapshotId"]["value"], 8);
        write_wire_value(
            &mut client,
            &omena_query::OmenaWorkspaceBoundRequestV1 {
                contract_version: "1".to_string(),
                snapshot_binding: binding,
                request: serde_json::to_value(request).map_err(|e| e.to_string())?,
            },
        )?;
        let stale = read_value(&mut reader)?;
        assert_eq!(
            stale["error"]["context"]["code"],
            "workspace.snapshot-mismatch"
        );
        state.shutdown.store(true, Ordering::Release);
        drop(reader);
        drop(client);
        server
            .join()
            .map_err(|_| "TCP server panicked".to_string())??;
        Ok(())
    }

    #[test]
    fn resident_format_reads_snapshot_sources_and_worker_token_cancels_cooperatively()
    -> Result<(), String> {
        let workspace = OmenaSdkWorkspaceV0::open(
            OmenaSdkSnapshotRequestV0 {
                workspace_root: "/virtual/omena-resident-format".to_string(),
            },
            vec![OmenaQueryStyleSourceInputV0 {
                style_path: "/virtual/omena-resident-format/Button.module.css".to_string(),
                style_source: ".button   {   color:   red;   background:   blue;   }\n".to_string(),
            }],
        )
        .map_err(|error| error.to_string())?;
        let snapshot_id = workspace.snapshot_id();
        let format_request = OmenaWorkspaceSessionRequestV0 {
            request_id: "resident-format-1".to_string(),
            protocol_version: OMENA_WORKSPACE_SESSION_PROTOCOL_VERSION_V0.to_string(),
            snapshot_id,
            operation: OmenaWorkspaceSessionOperationV0::Format,
            limits: omena_query::OmenaWorkspaceSessionLimitsV0 {
                deadline_ms: 5_000,
                max_response_bytes: 1024 * 1024,
            },
            payload: Some(serde_json::json!({
                "path": "/virtual/omena-resident-format/Button.module.css",
                "mode": "pretty"
            })),
        };
        let active_token = OmenadWorkerToken::new(Duration::from_secs(5));
        let formatted =
            execute_read_operation(workspace.clone(), &format_request, &active_token, true)
                .map_err(|error| error.to_string())?;
        assert_eq!(formatted["fileCount"], 1);
        assert_eq!(formatted["changedFileCount"], 1);

        let lint_request = OmenaWorkspaceSessionRequestV0 {
            request_id: "resident-lint-1".to_string(),
            protocol_version: OMENA_WORKSPACE_SESSION_PROTOCOL_VERSION_V0.to_string(),
            snapshot_id,
            operation: OmenaWorkspaceSessionOperationV0::Lint,
            limits: omena_query::OmenaWorkspaceSessionLimitsV0 {
                deadline_ms: 5_000,
                max_response_bytes: 1024 * 1024,
            },
            payload: Some(serde_json::json!({
                "root": "/virtual/omena-resident-format",
                "useResidentSnapshot": true
            })),
        };
        let linted = execute_read_operation(workspace.clone(), &lint_request, &active_token, true)
            .map_err(|error| error.to_string())?;
        assert_eq!(linted["product"], "omena-cli.lint-report");
        assert_eq!(linted["styleFileCount"], 1);

        let cancelled_token = OmenadWorkerToken::new(Duration::from_secs(5));
        cancelled_token.cancel();
        let cancelled =
            execute_read_operation(workspace.clone(), &format_request, &cancelled_token, true);
        assert!(
            cancelled.is_err(),
            "cancelled worker token must stop execution"
        );
        if let Err(error) = cancelled {
            assert_eq!(error.context.code, "daemon.request-cancelled");
        }
        let cancelled_lint =
            execute_read_operation(workspace, &lint_request, &cancelled_token, true);
        assert!(
            cancelled_lint.is_err(),
            "cancelled worker token must stop resident lint execution"
        );

        let active_count = Arc::new(AtomicUsize::new(0));
        {
            let _guard =
                ActiveWorkerGuard::try_acquire(&active_count, MAX_CONCURRENT_OMENAD_WORKERS)
                    .ok_or_else(|| "expected worker slot acquisition".to_string())?;
            assert_eq!(active_count.load(Ordering::Acquire), 1);
        }
        assert_eq!(active_count.load(Ordering::Acquire), 0);
        Ok(())
    }

    #[test]
    fn cas_worker_reservation_strictly_enforces_max_concurrent_workers_under_burst() {
        let active_count = Arc::new(AtomicUsize::new(0));
        let peak_observed = Arc::new(AtomicUsize::new(0));
        let completed = Arc::new(AtomicUsize::new(0));
        let thread_count = 48usize;
        let barrier = Arc::new(std::sync::Barrier::new(thread_count));
        let mut handles = Vec::with_capacity(thread_count);

        for _ in 0..thread_count {
            let active = Arc::clone(&active_count);
            let peak = Arc::clone(&peak_observed);
            let done = Arc::clone(&completed);
            let start_barrier = Arc::clone(&barrier);
            handles.push(thread::spawn(move || {
                start_barrier.wait();
                let _guard = loop {
                    if let Some(guard) =
                        ActiveWorkerGuard::try_acquire(&active, MAX_CONCURRENT_OMENAD_WORKERS)
                    {
                        break guard;
                    }
                    thread::yield_now();
                };
                let observed = active.load(Ordering::Acquire);
                let _ = peak.fetch_max(observed, Ordering::AcqRel);
                thread::sleep(Duration::from_millis(2));
                done.fetch_add(1, Ordering::Relaxed);
            }));
        }

        for handle in handles {
            let _ = handle.join();
        }
        assert_eq!(completed.load(Ordering::Acquire), thread_count);
        assert!(
            peak_observed.load(Ordering::Acquire) <= MAX_CONCURRENT_OMENAD_WORKERS,
            "peak active workers {} exceeded hard cap {}",
            peak_observed.load(Ordering::Acquire),
            MAX_CONCURRENT_OMENAD_WORKERS
        );
        assert_eq!(
            active_count.load(Ordering::Acquire),
            0,
            "all acquired worker slots must be released on drop"
        );
    }
}
