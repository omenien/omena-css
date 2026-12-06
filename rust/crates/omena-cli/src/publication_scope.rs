//! Invocation-scoped atomic publication boundary (`g153`).
//!
//! All multi-artifact CLI mutations stage into one `PublicationScopeV0` per
//! command invocation and commit atomically through a single
//! `WorkspaceEditTransaction` when sealed with the matching `SealTokenV0`.
//! This module contains zero direct filesystem mutation calls; every disk
//! operation flows exclusively through `workspace_edit_transaction`.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::workspace_edit_transaction::{
    ExpectedContentDigestV0, FileEditV0, WorkspaceEditPostconditionV0, WorkspaceEditSafetyClassV0,
    WorkspaceEditTransaction, WorkspaceEditTransactionErrorV0, WorkspaceEditTransactionReportV0,
};

static NEXT_PUBLICATION_SCOPE_ID: AtomicU64 = AtomicU64::new(1);

/// Opaque single-use seal token minted exclusively when a `PublicationScopeV0`
/// is opened. Prevents cross-scope or double commits.
#[derive(Debug)]
pub(crate) struct SealTokenV0 {
    scope_id: u64,
}

pub(crate) struct ScopedArtifactWriteV0 {
    pub path: PathBuf,
    pub expected: ExpectedContentDigestV0,
    pub content: Vec<u8>,
    pub postcondition: Option<WorkspaceEditPostconditionV0>,
}

/// Single-invocation publication scope that stages all output artifacts and
/// commits them through one atomic `WorkspaceEditTransaction`.
pub(crate) struct PublicationScopeV0 {
    scope_id: u64,
    invocation_name: &'static str,
    safety_class: WorkspaceEditSafetyClassV0,
    staged_paths: BTreeSet<PathBuf>,
    staged_writes: Vec<ScopedArtifactWriteV0>,
}

impl PublicationScopeV0 {
    pub(crate) fn open(
        invocation_name: &'static str,
        safety_class: WorkspaceEditSafetyClassV0,
    ) -> (Self, SealTokenV0) {
        let scope_id = NEXT_PUBLICATION_SCOPE_ID.fetch_add(1, Ordering::Relaxed);
        (
            Self {
                scope_id,
                invocation_name,
                safety_class,
                staged_paths: BTreeSet::new(),
                staged_writes: Vec::new(),
            },
            SealTokenV0 { scope_id },
        )
    }

    pub(crate) fn stage_write(&mut self, write: ScopedArtifactWriteV0) -> Result<(), String> {
        let Self {
            invocation_name,
            staged_paths,
            staged_writes,
            ..
        } = self;
        if !staged_paths.insert(write.path.clone()) {
            return Err(format!(
                "publication scope {invocation_name:?} refused duplicate artifact destination {}",
                write.path.display()
            ));
        }
        staged_writes.push(write);
        Ok(())
    }

    pub(crate) fn stage_bytes(
        &mut self,
        path: &Path,
        expected: ExpectedContentDigestV0,
        content: impl Into<Vec<u8>>,
        postcondition: Option<WorkspaceEditPostconditionV0>,
    ) -> Result<(), String> {
        self.stage_write(ScopedArtifactWriteV0 {
            path: path.to_path_buf(),
            expected,
            content: content.into(),
            postcondition,
        })
    }

    pub(crate) fn seal_and_commit(
        self,
        token: SealTokenV0,
    ) -> Result<Option<WorkspaceEditTransactionReportV0>, WorkspaceEditTransactionErrorV0> {
        if token.scope_id != self.scope_id {
            return Err(WorkspaceEditTransactionErrorV0::StaleInput {
                path: self.invocation_name.to_string(),
                expected_digest: format!("publication-scope:{}", self.scope_id),
                actual_digest: format!("seal-token:{}", token.scope_id),
            });
        }
        if self.staged_writes.is_empty() {
            return Ok(None);
        }
        let mut transaction = WorkspaceEditTransaction::new(None, self.safety_class);
        for write in self.staged_writes {
            let mut edit = FileEditV0::new(write.path.as_path(), write.content);
            if let Some(postcondition) = write.postcondition {
                edit = edit.with_postcondition(postcondition);
            }
            transaction = transaction.expect(write.expected).edit(edit);
        }
        transaction.commit().map(Some)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::sync::atomic::{AtomicU64, Ordering};

    static TEST_DIR_SEQ: AtomicU64 = AtomicU64::new(1);

    struct TempTestDir(PathBuf);

    impl TempTestDir {
        fn new(label: &str) -> Result<Self, String> {
            let seq = TEST_DIR_SEQ.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!(
                "omena-pub-scope-{label}-{}-{seq}",
                std::process::id()
            ));
            fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
            Ok(Self(dir))
        }

        fn path(&self) -> &Path {
            self.0.as_path()
        }
    }

    impl Drop for TempTestDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn publication_scope_commits_multiple_artifacts_atomically() -> Result<(), String> {
        let dir = TempTestDir::new("atomic")?;
        let css_path = dir.path().join("out.css");
        let json_path = dir.path().join("evidence.json");
        let css_expected =
            ExpectedContentDigestV0::observe(css_path.as_path()).map_err(|e| e.to_string())?;
        let json_expected =
            ExpectedContentDigestV0::observe(json_path.as_path()).map_err(|e| e.to_string())?;

        let (mut scope, token) =
            PublicationScopeV0::open("bundle", WorkspaceEditSafetyClassV0::EvidenceRequired);
        scope.stage_bytes(
            css_path.as_path(),
            css_expected,
            b".a { color: red; }\n".to_vec(),
            Some(WorkspaceEditPostconditionV0::text_reparse_for_destination()),
        )?;
        scope.stage_bytes(
            json_path.as_path(),
            json_expected,
            b"{\"ok\":true}\n".to_vec(),
            Some(WorkspaceEditPostconditionV0::json_reparse()),
        )?;
        let report = scope
            .seal_and_commit(token)
            .map_err(|error| error.to_string())?
            .ok_or_else(|| "expected transaction report".to_string())?;
        assert_eq!(report.edited_file_count, 2);
        assert_eq!(
            fs::read_to_string(&css_path).map_err(|e| e.to_string())?,
            ".a { color: red; }\n"
        );
        assert_eq!(
            fs::read_to_string(&json_path).map_err(|e| e.to_string())?,
            "{\"ok\":true}\n"
        );
        Ok(())
    }

    #[test]
    fn publication_scope_rolls_back_all_artifacts_when_second_postcondition_fails()
    -> Result<(), String> {
        let dir = TempTestDir::new("rollback")?;
        let css_path = dir.path().join("out.css");
        let json_path = dir.path().join("bad.json");
        let css_expected =
            ExpectedContentDigestV0::observe(css_path.as_path()).map_err(|e| e.to_string())?;
        let json_expected =
            ExpectedContentDigestV0::observe(json_path.as_path()).map_err(|e| e.to_string())?;

        let (mut scope, token) =
            PublicationScopeV0::open("bundle", WorkspaceEditSafetyClassV0::EvidenceRequired);
        scope.stage_bytes(
            css_path.as_path(),
            css_expected,
            b".a { color: red; }\n".to_vec(),
            None,
        )?;
        scope.stage_bytes(
            json_path.as_path(),
            json_expected,
            b"{invalid json".to_vec(),
            Some(WorkspaceEditPostconditionV0::json_reparse()),
        )?;
        let result = scope.seal_and_commit(token);
        assert!(result.is_err(), "invalid JSON postcondition must fail");
        assert!(
            !css_path.exists(),
            "first artifact must not leak to disk when scope commit fails"
        );
        assert!(!json_path.exists());
        Ok(())
    }

    #[test]
    fn publication_scope_rejects_cross_scope_seal_token_and_duplicate_paths() -> Result<(), String>
    {
        let dir = TempTestDir::new("cross-scope")?;
        let out_path = dir.path().join("out.css");
        let expected =
            ExpectedContentDigestV0::observe(out_path.as_path()).map_err(|e| e.to_string())?;
        let (mut scope_a, _token_a) =
            PublicationScopeV0::open("scope-a", WorkspaceEditSafetyClassV0::Safe);
        let (_scope_b, token_b) =
            PublicationScopeV0::open("scope-b", WorkspaceEditSafetyClassV0::Safe);

        scope_a.stage_bytes(
            out_path.as_path(),
            expected.clone(),
            b".a {}".to_vec(),
            None,
        )?;
        let duplicate = scope_a.stage_bytes(out_path.as_path(), expected, b".b {}".to_vec(), None);
        assert!(
            duplicate.is_err(),
            "duplicate path staging must fail closed"
        );

        let mismatched = scope_a.seal_and_commit(token_b);
        assert!(
            mismatched.is_err(),
            "cross-scope seal token must fail closed"
        );
        assert!(!out_path.exists());
        Ok(())
    }
}
