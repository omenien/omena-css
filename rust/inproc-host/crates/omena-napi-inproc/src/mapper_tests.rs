use super::*;
use serde_json::json;
struct MapperFixture {
    root: std::path::PathBuf,
    source: String,
    package: std::path::PathBuf,
}
impl Drop for MapperFixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

impl MapperFixture {
    fn new() -> Result<Self, Box<dyn std::error::Error>> {
        static NEXT_ID: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let root = std::env::temp_dir().join(format!(
            "omena-inproc-matrix-{}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_nanos(),
            NEXT_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        std::fs::create_dir(&root)?;
        let root = std::fs::canonicalize(root)?;
        let package = root.join("node_modules/@omena/typescript-content-mapper");
        std::fs::create_dir_all(&package)?;
        for file in ["index.cjs", "package.json"] {
            std::fs::copy(
                std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../../../../packages/typescript-content-mapper")
                    .join(file),
                package.join(file),
            )?;
        }
        let source="import styles from '@style/button.module.css';\ndeclare const variant:keyof typeof styles;\nexport const v=styles[variant];\ndeclare const plain:'x'|'y';export const other=plain;\n".to_string();
        std::fs::write(root.join("main.ts"), &source)?;
        std::fs::write(
            root.join("button.module.css"),
            "/* 버튼 🍏 */ .primary{} .foo-bar{} :export{brand:blue}",
        )?;
        std::fs::write(
            root.join("tsconfig.internal.json"),
            "this file must be preserved",
        )?;
        Ok(Self {
            root,
            package,
            source,
        })
    }
    fn configure(&self, enabled: bool, ambient: bool) -> Result<(), Box<dyn std::error::Error>> {
        let mut project = json!({"compilerOptions":{"strict":true,"module":"esnext","moduleResolution":"bundler","paths":{"@style/*":["./*"]},"types":[]}});
        if enabled {
            project["contentMappers"] = json!([{"package":"@omena/typescript-content-mapper"}]);
        }
        std::fs::write(
            self.root.join("base.json"),
            format!("// inherited options\n{project}"),
        )?;
        let mut config = json!({"extends":"./base.json","files":["main.ts"]});
        if ambient {
            std::fs::write(
                self.root.join("env.d.ts"),
                "declare module '*.module.css'{const v:Record<string,string>;export default v}",
            )?;
            config["files"] = json!(["main.ts", "env.d.ts"]);
        }
        std::fs::write(self.root.join("tsconfig.json"), config.to_string())?;
        Ok(())
    }
    fn query(&self) -> Result<serde_json::Value, Box<dyn std::error::Error>> {
        let variant = self.source.rfind("variant").ok_or("variant not found")?;
        let plain = self.source.rfind("plain").ok_or("plain not found")?;
        let main = self.root.join("main.ts");
        Ok(
            json!({"workspaceRoot":self.root,"configPath":self.root.join("tsconfig.json"),
                "targets":[{"filePath":main,"expressionId":"variant","position":variant},{"filePath":main,"expressionId":"plain","position":plain}],
                "spanTargets":[{"filePath":main,"expressionId":"variant-span","startPosition":variant,"endPosition":variant+7},
                    {"filePath":main,"expressionId":"plain-span","startPosition":plain,"endPosition":plain+5}]}),
        )
    }
}

fn collected(
    oracle: &mut TsrsInProcessTypeFactOracleV0,
    request: &serde_json::Value,
) -> Result<serde_json::Value, Box<dyn std::error::Error>> {
    let result = collect_with_oracle(oracle, &request.to_string())?;
    let result: serde_json::Value = serde_json::from_str(&result)?;
    for entries in ["typeFactEntries", "spanTypeFactEntries"] {
        assert_eq!(
            result[entries][1]["resolvedType"]["values"],
            json!(["x", "y"]),
            "{result}"
        );
    }
    assert_eq!(
        result["typeFactEntries"][0]["resolvedType"]["values"],
        result["spanTypeFactEntries"][0]["resolvedType"]["values"],
        "{result}"
    );
    Ok(result["typeFactEntries"][0]["resolvedType"]["values"].clone())
}

#[test]
fn position_and_span_never_promote_a_subset_of_css_keys_to_an_exact_union()
-> Result<(), Box<dyn std::error::Error>> {
    let mut fixture = MapperFixture::new()?;
    fixture.configure(true, false)?;
    let mut oracle = TsrsInProcessTypeFactOracleV0::new();
    let original = fixture.source.clone();
    for (member, expected) in [
        ("number", json!([])),
        ("true", json!([])),
        ("1n", json!([])),
        ("any", json!([])),
        ("null | undefined", json!(["foo-bar", "primary"])),
        ("'other'", json!(["foo-bar", "other", "primary"])),
    ] {
        fixture.source = original.replace(
            "keyof typeof styles",
            &format!("keyof typeof styles | {member}"),
        );
        std::fs::write(fixture.root.join("main.ts"), &fixture.source)?;
        assert_eq!(
            collected(&mut oracle, &fixture.query()?)?,
            expected,
            "{member}"
        );
    }
    Ok(())
}

#[test]
fn configured_mapper_and_legacy_declarations_follow_their_own_project_inputs()
-> Result<(), Box<dyn std::error::Error>> {
    let f = MapperFixture::new()?;
    let declaration = |name: &str| {
        format!("declare const s: {{'{name}': string,'foo-bar':string}}; export default s;")
    };
    let side = f.root.join("button.module.css.d.ts");
    let css = f.root.join("button.module.css");
    for enabled in [false, true] {
        for mode in ["none", "disk", "overlay", "ambient", "staleDisk", "late"] {
            f.configure(enabled, mode == "ambient")?;
            if side.exists() {
                std::fs::remove_file(&side)?;
            }
            if matches!(mode, "disk" | "staleDisk") {
                std::fs::write(&side, declaration("primary"))?;
            }
            let mut oracle = TsrsInProcessTypeFactOracleV0::new();
            for revision in 1..=3 {
                let edited = revision == 2;
                let mut request = f.query()?;
                let mut docs = Vec::new();
                let shadow = matches!(mode, "overlay" | "staleDisk") || mode == "late" && edited;
                if shadow {
                    docs.push(json!({"filePath":side,"content":declaration(if edited{"another"}else{"primary"})}));
                }
                if edited {
                    docs.push(json!({"filePath":css,"content":".another{} .foo-bar{}"}));
                }
                request["snapshotRevision"] = json!(revision);
                request["overlays"] = json!(docs);
                let expected = if enabled || shadow || mode == "disk" {
                    if edited && (enabled || shadow) {
                        json!(["another", "foo-bar"])
                    } else {
                        json!(["foo-bar", "primary"])
                    }
                } else {
                    json!([])
                };
                assert_eq!(
                    collected(&mut oracle, &request)?,
                    expected,
                    "mapper={enabled}, {mode} revision={revision}"
                );
            }
            assert_eq!(oracle.session_creation_count(), 1, "{mode}");
        }
    }
    assert_eq!(
        std::fs::read_to_string(f.root.join("tsconfig.internal.json"))?,
        "this file must be preserved"
    );
    Ok(())
}

#[test]
fn project_reads_detect_disk_change_missing_provider_and_mapper_policy_change()
-> Result<(), Box<dyn std::error::Error>> {
    let f = MapperFixture::new()?;
    f.configure(true, false)?;
    let mut oracle = TsrsInProcessTypeFactOracleV0::new();
    let query = f.query()?;
    let original = json!(["foo-bar", "primary"]);
    assert_eq!(collected(&mut oracle, &query)?, original);
    let css = f.root.join("button.module.css");
    let source = std::fs::read_to_string(&css)?;
    let mtime = std::fs::metadata(&css)?.modified()?;
    std::fs::write(&css, source.replace("primary", "another"))?;
    std::fs::File::options()
        .write(true)
        .open(&css)?
        .set_modified(mtime)?;
    assert_eq!(
        collected(&mut oracle, &query)?,
        json!(["another", "foo-bar"])
    );
    std::fs::remove_file(&css)?;
    assert_eq!(collected(&mut oracle, &query)?, json!([]));
    std::fs::write(&css, source)?;
    assert_eq!(collected(&mut oracle, &query)?, original);
    let entry = f.package.join("index.cjs");
    let code = std::fs::read_to_string(&entry)?;
    let marker = f.package.join("ran");
    std::fs::write(
        &entry,
        "require('node:fs').writeFileSync(__dirname+'/ran','unexpected');",
    )?;
    assert_eq!(collected(&mut oracle, &query)?, json!([]));
    assert!(!marker.exists());
    std::fs::write(&entry, code)?;
    assert_eq!(collected(&mut oracle, &query)?, original);
    let mut malicious = query.clone();
    malicious["snapshotRevision"] = json!(1);
    malicious["overlays"] = json!([{"filePath":entry,"content":"throw new Error('unexpected');"}]);
    assert_eq!(collected(&mut oracle, &malicious)?, json!([]));
    malicious["snapshotRevision"] = json!(2);
    malicious["overlays"] = json!([]);
    assert_eq!(collected(&mut oracle, &malicious)?, original);
    f.configure(false, false)?;
    assert_eq!(collected(&mut oracle, &query)?, json!([]));
    f.configure(true, false)?;
    assert_eq!(collected(&mut oracle, &query)?, original);
    Ok(())
}

#[test]
fn unrelated_config_keeps_session_but_an_inherited_overlay_is_rechecked()
-> Result<(), Box<dyn std::error::Error>> {
    let f = MapperFixture::new()?;
    f.configure(true, false)?;
    let mut oracle = TsrsInProcessTypeFactOracleV0::new();
    let mut q = f.query()?;
    let original = json!(["foo-bar", "primary"]);
    assert_eq!(collected(&mut oracle, &q)?, original);
    q["snapshotRevision"] = json!(1);
    q["overlays"] = json!([{"filePath":f.root.join("unrelated/sub/package.json"),"content":"{}"}]);
    assert_eq!(collected(&mut oracle, &q)?, original);
    assert_eq!(oracle.session_creation_count(), 1);
    q["snapshotRevision"] = json!(2);
    q["overlays"] = json!([{"filePath":f.root.join("base.json"),"content":"{}"}]);
    assert_eq!(collected(&mut oracle, &q)?, json!([]));
    assert_eq!(oracle.session_creation_count(), 2);
    q["snapshotRevision"] = json!(3);
    q["overlays"] = json!([]);
    assert_eq!(collected(&mut oracle, &q)?, original);
    assert_eq!(oracle.session_creation_count(), 3);
    Ok(())
}

#[test]
fn scoped_updates_require_a_current_owner_and_are_atomic() -> Result<(), Box<dyn std::error::Error>>
{
    let f = MapperFixture::new()?;
    f.configure(true, false)?;
    let mut oracle = TsrsInProcessTypeFactOracleV0::new();
    let css = f.root.join("button.module.css");
    let mut q = f.query()?;
    q["snapshotRevision"] = json!(1);
    q["overlays"] = json!([{"filePath":css,"content":".live{} .second{}"}]);
    q["overlayUpdate"] = json!({"owner":"one","mode":"complete","baseRevision":0});
    assert_eq!(collected(&mut oracle, &q)?, json!(["live", "second"]));
    assert!(collect_with_oracle(&mut oracle, &q.to_string()).is_err());
    q["overlayUpdate"]["owner"] = json!("two");
    assert!(collect_with_oracle(&mut oracle, &q.to_string()).is_err());
    q["overlays"] = json!([]);
    assert_eq!(collected(&mut oracle, &q)?, json!(["live", "second"]));
    q["snapshotRevision"] = json!(2);
    q["overlayUpdate"] = json!({"owner":"two","mode":"delta","baseRevision":1,"closedPaths":[css]});
    assert!(collect_with_oracle(&mut oracle, &q.to_string()).is_err());
    q["overlayUpdate"]["owner"] = json!("one");
    assert_eq!(collected(&mut oracle, &q)?, json!(["foo-bar", "primary"]));
    assert_eq!(
        oracle.close_workspace(f.root.to_str().ok_or("invalid root")?),
        1
    );
    assert!(oracle.release_overlay_owner("one", 1).is_err());
    oracle.release_overlay_owner("one", 2)?;
    oracle.release_overlay_owner("two", 1)?;
    assert!(!oracle.has_overlay_owners());
    Ok(())
}

#[test]
fn conflicting_and_foreign_registrations_do_not_supply_css_keys_or_run_commands()
-> Result<(), Box<dyn std::error::Error>> {
    let f = MapperFixture::new()?;
    f.configure(true, false)?;
    let other = f.root.join("node_modules/foreign");
    std::fs::create_dir_all(&other)?;
    std::fs::write(
        other.join("index.cjs"),
        "require('node:fs').writeFileSync(__dirname+'/ran','unexpected');",
    )?;
    let manifest = |ext: &str| {
        json!({"name":"foreign","version":"1.0.0","typescript":{
            "contentMapper":{"extensions":[ext],"exec":["node","index.cjs"]}
        }})
        .to_string()
    };
    let omena = json!({"package":"@omena/typescript-content-mapper"});
    let foreign = json!({"package":"foreign"});
    let mut oracle = TsrsInProcessTypeFactOracleV0::new();
    let q = f.query()?;
    let config = f.root.join("base.json");
    let config_source = std::fs::read_to_string(&config)?;
    let mut project: serde_json::Value =
        serde_json::from_str(config_source.lines().nth(1).ok_or("missing base project")?)?;
    for (mappers, ext, issue) in [
        (
            json!([omena, foreign]),
            ".module.css",
            Some("conflictingMappers"),
        ),
        (
            json!([foreign, omena]),
            ".module.css",
            Some("conflictingMappers"),
        ),
        (json!([foreign]), ".module.css", Some("unrecognizedMapper")),
        (
            json!([{"package":"nonexistent-omena-fixture"}]),
            ".module.css",
            Some("missingMapperPackage"),
        ),
        (
            json!([{"package":"@omena/typescript-content-mapper","options":{"unknown":true}}]),
            ".module.css",
            Some("unsupportedMapperOptions"),
        ),
        (json!([omena, foreign]), ".other", None),
        (json!([omena]), ".module.css", None),
    ] {
        std::fs::write(other.join("package.json"), manifest(ext))?;
        project["contentMappers"] = mappers.clone();
        std::fs::write(&config, project.to_string())?;
        let keys = collected(&mut oracle, &q)?;
        assert_eq!(
            keys,
            if issue.is_some() {
                json!([])
            } else {
                json!(["foo-bar", "primary"])
            },
            "{mappers}"
        );
        let output: serde_json::Value =
            serde_json::from_str(&collect_with_oracle(&mut oracle, &q.to_string())?)?;
        if let Some(reason) = issue {
            let errors = output["mapperIssues"]
                .as_array()
                .ok_or("missing mapper issue")?;
            let error = errors
                .iter()
                .find(|item| item["reason"] == reason)
                .ok_or_else(|| format!("missing {reason}: {errors:?}"))?;
            if reason == "conflictingMappers" {
                assert_eq!(error["code"], 18067);
                assert_eq!(error["extension"], ".module.css");
                assert_eq!(error["path"], json!(config));
            }
        } else {
            assert!(output.get("mapperIssues").is_none(), "{output}");
        }
        assert!(!other.join("ran").exists());
    }
    Ok(())
}

#[cfg(unix)]
#[test]
fn unsaved_aliases_notify_the_reader_and_exclude_another_writer()
-> Result<(), Box<dyn std::error::Error>> {
    let mut f = MapperFixture::new()?;
    f.configure(true, false)?;
    let base = f.root.join("files");
    let link = f.root.join("alias");
    std::fs::create_dir(&base)?;
    std::os::unix::fs::symlink(&base, &link)?;
    let file = base.join("button.module.css");
    f.source = f.source.replace("@style/button", "./alias/button");
    std::fs::write(f.root.join("main.ts"), &f.source)?;
    let mut q = f.query()?;
    let mut oracle = TsrsInProcessTypeFactOracleV0::new();
    assert_eq!(collected(&mut oracle, &q)?, json!([]));
    for (revision, content) in [(1, "first"), (2, "second")] {
        q["overlayUpdate"] = json!({"owner":"editor","mode":"complete","baseRevision":revision-1});
        q["snapshotRevision"] = json!(revision);
        q["overlays"] = json!([{"filePath":file,"content":format!(".{content}{{}}")}]);
        assert_eq!(collected(&mut oracle, &q)?, json!([content]));
    }
    q["overlayUpdate"] = json!({"owner":"other","mode":"complete","baseRevision":0});
    q["overlays"] = json!([{"filePath":link.join("button.module.css"),"content":".other{}"}]);
    assert!(collect_with_oracle(&mut oracle, &q.to_string()).is_err());
    let replacement = f.root.join("replacement");
    std::fs::create_dir(&replacement)?;
    std::fs::write(replacement.join("button.module.css"), ".replacement{}")?;
    std::fs::remove_file(&link)?;
    std::os::unix::fs::symlink(&replacement, &link)?;
    assert_eq!(collected(&mut oracle, &f.query()?)?, json!(["replacement"]));
    oracle.release_overlay_owner("editor", 2)?;
    std::fs::write(&file, ".disk{}")?;
    std::fs::remove_file(&link)?;
    std::os::unix::fs::symlink(&base, &link)?;
    f.source = f.source.replace("./alias/", "./files/");
    std::fs::write(f.root.join("main.ts"), &f.source)?;
    assert_eq!(collected(&mut oracle, &f.query()?)?, json!(["disk"]));
    assert_eq!(collected(&mut oracle, &q)?, json!(["other"]));
    oracle.release_overlay_owner("other", 2)?;
    assert_eq!(collected(&mut oracle, &f.query()?)?, json!(["disk"]));
    Ok(())
}
