//! The tsrs host owns project resolution, including extends, references and
//! mapper precedence. Its only transport here is a closed in-memory dispatcher.
//! Workspace commands, package code and process launch are never executed.
use mapper::ProtocolJson;
use omena_query::{
    OmenaBundlerHostProjectModuleRequestV0, OmenaBundlerHostViewV0, OmenaQueryStyleSourceInputV0,
    OmenaWorkspaceSnapshotIdV0, project_omena_bundler_host_module_v0,
};
use std::{
    collections::BTreeMap,
    io::{self, Cursor, Read, Write},
    path::Path,
    sync::{Arc, Mutex, mpsc},
};
use tsrs_contentmapper as mapper;
use tsrs_core::json::Value;
use tsrs_ipc::{Closer, ReadWriteCloser, jsonrpc};
use tsrs_vfs::FS;

const PACKAGE: &str = "@omena/typescript-content-mapper";
const ENTRY: &str = include_str!("../../../../../packages/typescript-content-mapper/index.cjs");
const MANIFEST: &str =
    include_str!("../../../../../packages/typescript-content-mapper/package.json");

pub(super) struct LocalMapper {
    pub fs: Arc<dyn FS>,
    pub reads: super::ProjectReads,
}

impl LocalMapper {
    fn verify_package(&self, command: &[String], dir: &str) -> Result<(), &'static str> {
        if command != ["node", "index.cjs"] || !Path::new(dir).is_absolute() {
            return Err("unrecognizedMapper");
        }
        let reference = serde_json::from_str::<serde_json::Value>(MANIFEST)
            .map_err(|_| "invalidBuiltInManifest")?;
        let source = self
            .fs
            .read_file(&format!("{dir}/package.json"))
            .ok_or("missingMapperPackage")?;
        let installed = serde_json::from_str::<serde_json::Value>(&source)
            .map_err(|_| "invalidMapperManifest")?;
        if installed["name"] != PACKAGE {
            return Err("unrecognizedMapper");
        }
        let workspace =
            installed["private"] == true && installed["version"] == reference["version"];
        if !workspace && installed["version"] != env!("CARGO_PKG_VERSION") {
            return Err("mapperVersionMismatch");
        }
        if installed["typescript"]["contentMapper"] != reference["typescript"]["contentMapper"] {
            return Err("mapperManifestMismatch");
        }
        if self.fs.read_file(&format!("{dir}/index.cjs")).as_deref() != Some(ENTRY) {
            return Err("mapperSourceMismatch");
        }
        Ok(())
    }
}

impl mapper::Spawner for LocalMapper {
    fn spawn(
        &self,
        command: &[String],
        dir: &str,
        _: Option<Box<dyn Write + Send>>,
    ) -> Result<ReadWriteCloser, String> {
        if let Err(reason) = self.verify_package(command, dir) {
            let message = "External content mapper execution is disabled. Only the matching built-in Omena projection is available.";
            self.reads
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .issues
                .refused
                .insert(super::MapperIssue::local(dir, reason, message));
            return Err(message.into());
        }
        let (tx, rx) = mpsc::channel();
        let stream = Arc::new(Responses(Mutex::new(Some(tx))));
        Ok(ReadWriteCloser {
            reader: Box::new(Reader {
                rx,
                frame: Cursor::default(),
            }),
            writer: Box::new(Writer {
                responses: Arc::clone(&stream),
                frame: Vec::new(),
                dispatcher: Dispatcher {
                    reads: Arc::clone(&self.reads),
                    ..Default::default()
                },
            }),
            closer: stream,
        })
    }
}

struct Responses(Mutex<Option<mpsc::Sender<Vec<u8>>>>);

impl Closer for Responses {
    fn close(&self) -> io::Result<()> {
        self.0
            .lock()
            .map_err(|_| io::Error::other("Omena mapper is unavailable"))?
            .take();
        Ok(())
    }
}

struct Reader {
    rx: mpsc::Receiver<Vec<u8>>,
    frame: Cursor<Vec<u8>>,
}

impl Read for Reader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        if self.frame.position() == self.frame.get_ref().len() as u64 {
            let Ok(frame) = self.rx.recv() else {
                return Ok(0);
            };
            self.frame = Cursor::new(frame);
        }
        self.frame.read(buf)
    }
}

struct Writer {
    responses: Arc<Responses>,
    frame: Vec<u8>,
    dispatcher: Dispatcher,
}

impl Write for Writer {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        self.frame.extend_from_slice(data);
        Ok(data.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        // tsrs_ipc flushes a complete frame per request. Use its codec in
        // both directions. The connection's existing reader owns this queue.
        if self.frame.is_empty() {
            return Ok(());
        }
        let invalid =
            |error: tsrs_ipc::Error| io::Error::new(io::ErrorKind::InvalidData, error.to_string());
        let body = jsonrpc::new_reader(self.frame.as_slice())
            .read()
            .map_err(invalid)?;
        self.frame.clear();
        let request = jsonrpc::Message::unmarshal(&body).map_err(invalid)?;
        let result = self.dispatcher.request(&request.method, request.params);
        let Some(id) = request.id else { return Ok(()) };
        let text = match result {
            Ok(value) => jsonrpc::marshal_response_message(Some(&id), Some(&value), None),
            Err(message) => jsonrpc::marshal_response_message(
                Some(&id),
                None,
                Some(&jsonrpc::ResponseError {
                    code: -32602,
                    message,
                    data: None,
                }),
            ),
        }
        .map_err(invalid)?;
        let mut frame = Vec::new();
        jsonrpc::new_writer(&mut frame)
            .write(text.as_bytes())
            .map_err(invalid)?;
        self.responses
            .0
            .lock()
            .map_err(|_| io::Error::other("Omena mapper is unavailable"))?
            .as_ref()
            .ok_or(io::ErrorKind::BrokenPipe)?
            .send(frame)
            .map_err(|_| io::ErrorKind::BrokenPipe.into())
    }
}

#[derive(Default)]
struct Dispatcher {
    reads: super::ProjectReads,
    initialized: bool,
    projects: BTreeMap<String, String>,
    revision: u64,
}

impl Dispatcher {
    fn request(&mut self, method: &str, params: Option<Value>) -> Result<Value, String> {
        match method {
            mapper::METHOD_INITIALIZE if !self.initialized => {
                let hello: mapper::InitializeParams = mapper::unmarshal(params)?;
                if !hello
                    .position_encodings
                    .contains(&mapper::PositionEncoding::UTF8)
                {
                    return Err("The internal Omena mapper requires byte positions.".into());
                }
                self.initialized = true;
                Ok(mapper::InitializeResult {
                    position_encoding: mapper::PositionEncoding::UTF8,
                    diagnostic_source: "omena".to_string(),
                }
                .marshal_json())
            }
            mapper::METHOD_OPEN_PROJECT if self.initialized => {
                let project: mapper::OpenProjectParams = mapper::unmarshal(params)?;
                if self
                    .reads
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .issues
                    .blocked_configs
                    .contains(&project.config_file_name)
                {
                    return Err("Conflicting content mapper registrations for .module.css.".into());
                }
                if self.projects.contains_key(&project.project_handle)
                    || project.project_handle.is_empty()
                {
                    return Err("Invalid Omena project handle.".into());
                }
                if !matches!(&project.options, None | Some(Value::Null))
                    && !matches!(&project.options,Some(Value::Object(options)) if options.is_empty())
                {
                    let message = "Omena content mapper options are unsupported.";
                    self.reads
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .issues
                        .refused
                        .insert(super::MapperIssue::local(
                            &project.config_file_name,
                            "unsupportedMapperOptions",
                            message,
                        ));
                    return Err(message.into());
                }
                self.projects
                    .insert(project.project_handle, project.config_file_name);
                Ok(mapper::OpenProjectResult::default().marshal_json())
            }
            mapper::METHOD_CLOSE_PROJECT if self.initialized => {
                let project: mapper::CloseProjectParams = mapper::unmarshal(params)?;
                self.projects.remove(&project.project_handle);
                Ok(Value::Null)
            }
            mapper::METHOD_TRANSFORM if self.initialized => {
                let file: mapper::TransformParams = mapper::unmarshal(params)?;
                let config = self
                    .projects
                    .get(&file.project_handle)
                    .ok_or("Closed Omena project.")?;
                if !Path::new(&file.file_name).is_absolute()
                    || !file.file_name.ends_with(".module.css")
                {
                    return Err("Expected a plain .module.css file.".into());
                }
                self.revision = self
                    .revision
                    .checked_add(1)
                    .ok_or("Omena revision limit.")?;
                let root = Path::new(config)
                    .parent()
                    .and_then(Path::to_str)
                    .unwrap_or_default();
                let result =
                    project_omena_bundler_host_module_v0(OmenaBundlerHostProjectModuleRequestV0 {
                        preprocessed_css_paths: None,
                        view: Some(OmenaBundlerHostViewV0::Declaration),
                        snapshot_id: OmenaWorkspaceSnapshotIdV0 {
                            value: self.revision,
                        },
                        workspace_root: root.to_owned(),
                        style_path: file.file_name.clone(),
                        style_sources: vec![OmenaQueryStyleSourceInputV0 {
                            style_path: file.file_name,
                            style_source: file.content,
                        }],
                        package_manifests: vec![],
                    });
                let projection = result
                    .module_projection
                    .ok_or("Omena projection unavailable.")?;
                let mut mappings = Vec::new();
                for span in projection.declaration_spans {
                    let Some(source) = span.source else { continue };
                    let pos = |n| {
                        i32::try_from(n)
                            .map_err(|_| "Omena mapping exceeds the host coordinate limit.")
                    };
                    // Exact source positions. Hover, definition, references and highlights only.
                    mappings.push(vec![
                        pos(span.start_byte)?,
                        pos(span.end_byte - span.start_byte)?,
                        pos(source.start_byte)?,
                        pos(source.end_byte - source.start_byte)?,
                        0,
                        1 | 8 | 64 | 128,
                    ]);
                }
                Ok(mapper::TransformResult {
                    mapped_output: mapper::MappedOutput {
                        text: result.typescript_declaration,
                        extension: ".ts".to_owned(),
                        mappings,
                        ..Default::default()
                    },
                    ..Default::default()
                }
                .marshal_json())
            }
            _ => Err("Unsupported Omena mapper request.".into()),
        }
    }
}
