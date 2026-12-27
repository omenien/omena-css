//! Sass Interface File v1 contracts for Omena CSS.
//!
//! SIF v1 is the local, deterministic artifact that lets resolver and
//! diagnostic layers stop treating external Sass modules as blind
//! `externalIgnored` gaps. This crate is deliberately pure data plus hashing:
//! it performs no Sass evaluation, package execution, filesystem traversal, or
//! network access.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

mod generator;
mod npm_provenance;
mod shard_trust;
mod structural_diff;

pub use generator::*;
pub use npm_provenance::*;
pub use shard_trust::*;
pub use structural_diff::*;

pub const OMENA_SIF_VERSION_V1: &str = "1";
pub const OMENA_LOCK_CURRENT_MIN_VERSION_V1: &str = env!("CARGO_PKG_VERSION");
pub const OMENA_SIF_HASH_ALGORITHM_V1: &str = "blake3";
pub const OMENA_SIF_ATTESTATION_VERIFICATION_REPORT_PRODUCT_V1: &str =
    "omena-sif.attestation-verification-report";
pub const OMENA_SIF_ATTESTATION_VERIFICATION_REPORT_SCHEMA_VERSION_V1: &str = "1";
pub const OMENA_SIF_V1_SCHEMA_JSON: &str = include_str!("../schema/sif-v1.schema.json");
pub const OMENA_LIF_EXPORTS_V1_SCHEMA_JSON: &str =
    include_str!("../schema/lif-exports-v1.schema.json");
pub const OMENA_LOCK_V1_SCHEMA_JSON: &str = include_str!("../schema/lock-v1.schema.json");
pub const OMENA_SIF_ATTESTATION_VERIFICATION_REPORT_V1_SCHEMA_JSON: &str =
    include_str!("../schema/attestation-verification-report-v1.schema.json");
pub const OMENA_SIF_SHARD_TRUST_ENVELOPE_V1_SCHEMA_JSON: &str =
    include_str!("../schema/shard-trust-envelope-v1.schema.json");
pub const OMENA_SIF_PROVENANCE_ADVISORY_REPORT_V0_SCHEMA_JSON: &str =
    include_str!("../schema/provenance-advisory-report-v0.schema.json");

/// Normalize the authored spelling used to match a SIF location.
///
/// This removes the local `file://` marker and uses forward slashes so callers
/// that resolve filesystem identity and callers that compare authored
/// locations begin from the same spelling. It does not resolve symlinks or
/// relative paths; filesystem-owning boundaries remain responsible for that.
pub fn normalize_omena_sif_location_spelling_v1(location: &str) -> String {
    location
        .strip_prefix("file://")
        .unwrap_or(location)
        .replace('\\', "/")
}

const IN_TOTO_STATEMENT_TYPE_V1: &str = "https://in-toto.io/Statement/v1";
const SLSA_PROVENANCE_PREDICATE_TYPE_V1: &str = "https://slsa.dev/provenance/v1";

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct OmenaSifDigestV1(String);

impl OmenaSifDigestV1 {
    pub fn as_str(&self) -> &str {
        &self.0
    }

    fn from_blake3_bytes(bytes: &[u8]) -> Self {
        let hash = blake3::hash(bytes);
        Self(format!("{OMENA_SIF_HASH_ALGORITHM_V1}:{}", hash.to_hex()))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaSifV1 {
    pub sif_version: String,
    pub canonical_url: String,
    pub generator: OmenaSifGeneratorV1,
    pub source: OmenaSifSourceV1,
    pub exports: OmenaSifExportsV1,
    /// Source-level loads not described by the V1 forward table. These
    /// identify requirements, never a claim that the compiler evaluated a
    /// configuration. Absent on legacy SIFs and ordinary no-input artifacts.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub source_requirements: Vec<OmenaSifSourceRequirementV1>,
    pub dependencies: Vec<OmenaSifDependencyInterfaceHashV1>,
    pub fingerprints: OmenaSifFingerprintChainV1,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaSifSourceRequirementV1 {
    pub specifier: String,
    pub kind: OmenaSifSourceRequirementKindV1,
    pub configured: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OmenaSifSourceRequirementKindV1 {
    Use,
    Import,
    Forward,
}

impl OmenaSifV1 {
    /// Every selected module input participates in snapshot admission,
    /// including an ordinary use that exports no forwarded members.
    pub fn dependency_specifiers(
        &self,
    ) -> impl Iterator<Item = (&String, OmenaSifSourceRequirementKindV1)> {
        use OmenaSifSourceRequirementKindV1 as Kind;
        self.exports
            .forwards
            .iter()
            .map(|e| (&e.canonical_url, Kind::Forward))
            .chain(
                self.dependencies
                    .iter()
                    .map(|e| (&e.canonical_url, Kind::Use)),
            )
            .chain(
                self.source_requirements
                    .iter()
                    .map(|e| (&e.specifier, e.kind)),
            )
    }

    pub fn from_static_exports(
        canonical_url: impl Into<String>,
        generator: OmenaSifGeneratorV1,
        source: OmenaSifSourceV1,
        exports: OmenaSifExportsV1,
        dependencies: Vec<OmenaSifDependencyInterfaceHashV1>,
        source_bytes: &[u8],
    ) -> Result<Self, serde_json::Error> {
        let fingerprints = compute_omena_sif_fingerprint_chain_v1(
            source_bytes,
            generator.toolchain_id.as_str(),
            &exports,
            &dependencies,
        )?;
        Ok(Self {
            sif_version: OMENA_SIF_VERSION_V1.to_string(),
            canonical_url: canonical_url.into(),
            generator,
            source,
            exports,
            source_requirements: Vec::new(),
            dependencies: sorted_omena_sif_dependencies_v1(dependencies),
            fingerprints,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaSifGeneratorV1 {
    pub name: String,
    pub version: String,
    pub toolchain_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaSifSourceV1 {
    pub syntax: OmenaSifSourceSyntaxV1,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum OmenaSifSourceSyntaxV1 {
    Css,
    Scss,
    Sass,
    Less,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaSifExportsV1 {
    pub variables: Vec<OmenaSifVariableExportV1>,
    pub mixins: Vec<OmenaSifCallableExportV1>,
    pub functions: Vec<OmenaSifCallableExportV1>,
    pub placeholders: Vec<OmenaSifPlaceholderExportV1>,
    pub forwards: Vec<OmenaSifForwardExportV1>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaLifExportsV1 {
    #[serde(flatten)]
    pub sif_exports: OmenaSifExportsV1,
    pub less_variables: Vec<OmenaLifLessVariableExportV1>,
    pub less_mixins: Vec<OmenaLifLessMixinExportV1>,
    pub less_detached_rulesets: Vec<OmenaLifLessDetachedRulesetExportV1>,
}

impl OmenaLifExportsV1 {
    pub fn from_sif_exports(sif_exports: OmenaSifExportsV1) -> Self {
        Self {
            sif_exports,
            ..Self::default()
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaLifLessVariableExportV1 {
    pub name: String,
    pub value_repr: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaLifLessMixinExportV1 {
    pub name: String,
    pub parameters: Vec<OmenaSifParameterV1>,
    pub guarded: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaLifLessDetachedRulesetExportV1 {
    pub name: String,
    pub member_names: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaSifVariableExportV1 {
    pub name: String,
    pub defaulted: bool,
    pub value_repr: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaSifCallableExportV1 {
    pub name: String,
    pub parameters: Vec<OmenaSifParameterV1>,
    pub accepts_content: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaSifParameterV1 {
    pub name: String,
    pub default_value_repr: Option<String>,
    pub variadic: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaSifPlaceholderExportV1 {
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaSifForwardExportV1 {
    pub canonical_url: String,
    pub prefix: Option<String>,
    pub show: Vec<String>,
    pub hide: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaSifDependencyInterfaceHashV1 {
    pub canonical_url: String,
    pub interface_hash: OmenaSifDigestV1,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaSifFingerprintChainV1 {
    pub hash_algorithm: String,
    pub leaf_hash: OmenaSifDigestV1,
    pub interface_hash: OmenaSifDigestV1,
    pub transitive_hash: OmenaSifDigestV1,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaLockV1 {
    pub lockfile_version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub omena_min_version: Option<String>,
    pub entries: Vec<OmenaLockSifEntryV1>,
}

impl OmenaLockV1 {
    pub fn new(entries: Vec<OmenaLockSifEntryV1>) -> Self {
        Self::new_with_min_version(entries, Some(OMENA_LOCK_CURRENT_MIN_VERSION_V1.to_string()))
    }

    pub fn new_with_min_version(
        entries: Vec<OmenaLockSifEntryV1>,
        omena_min_version: Option<String>,
    ) -> Self {
        Self {
            lockfile_version: OMENA_SIF_VERSION_V1.to_string(),
            omena_min_version,
            entries: sorted_omena_lock_entries_v1(entries),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaLockSifEntryV1 {
    pub canonical_url: String,
    pub sif_path: String,
    pub sif_hash: OmenaSifDigestV1,
    pub interface_hash: OmenaSifDigestV1,
    pub transitive_hash: OmenaSifDigestV1,
    #[serde(default = "default_omena_sif_trust_tier_v1")]
    pub trust_tier: OmenaSifTrustTierV1,
    #[serde(default)]
    pub attestation_references: Vec<OmenaSifAttestationReferenceV1>,
    #[serde(default)]
    pub attestation_verifications: Vec<OmenaSifAttestationVerificationV1>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum OmenaSifTrustTierV1 {
    #[serde(rename = "t0")]
    T0,
    #[default]
    #[serde(rename = "t1")]
    T1,
    #[serde(rename = "t2")]
    T2,
    #[serde(rename = "t3")]
    T3,
}

impl OmenaSifTrustTierV1 {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::T0 => "t0",
            Self::T1 => "t1",
            Self::T2 => "t2",
            Self::T3 => "t3",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaSifAttestationReferenceV1 {
    pub kind: String,
    pub reference: String,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaSifAttestationVerificationV1 {
    pub kind: String,
    pub reference: String,
    pub verifier: String,
    pub verified_trust_tier: OmenaSifTrustTierV1,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verified_tlog_integrated_time: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sigstore_verification_policy: Option<OmenaSifSigstoreVerificationPolicyV1>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub certificate_issuer: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub certificate_identity: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attestation_statement: Option<OmenaSifAttestationStatementV1>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaSifSigstoreVerificationPolicyV1 {
    pub trusted_root: String,
    pub transparency_log: bool,
    pub timestamp: bool,
    pub certificate_chain: bool,
    pub signed_certificate_timestamp: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaSifAttestationStatementV1 {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub statement_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub predicate_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_repository: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_ref: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_commit: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub builder_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub build_type: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub subject_names: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub subject_digests: Vec<OmenaSifAttestationSubjectDigestV1>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaSifAttestationSubjectDigestV1 {
    pub name: String,
    pub algorithm: String,
    pub digest: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaSifAttestationVerificationReportV1 {
    pub schema_version: String,
    pub product: String,
    pub verified: bool,
    pub kind: String,
    pub reference: String,
    pub verifier: String,
    pub verified_trust_tier: OmenaSifTrustTierV1,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verified_tlog_integrated_time: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sigstore_verification_policy: Option<OmenaSifSigstoreVerificationPolicyV1>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub certificate_issuer: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub certificate_identity: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attestation_statement: Option<OmenaSifAttestationStatementV1>,
    pub subject_canonical_url: String,
    pub subject_sif_hash: OmenaSifDigestV1,
}

pub fn read_omena_sif_attestation_verification_report_json_v1(
    source: &str,
) -> Result<OmenaSifAttestationVerificationReportV1, serde_json::Error> {
    serde_json::from_str(source)
}

pub fn apply_omena_sif_attestation_verification_report_to_lock_entry_v1(
    entry: &mut OmenaLockSifEntryV1,
    report: &OmenaSifAttestationVerificationReportV1,
) -> Result<bool, String> {
    validate_omena_sif_attestation_verification_report_v1(report)?;
    if !report.verified {
        return Err("attestation verification report is not marked verified".to_string());
    }
    if report.verified_trust_tier < OmenaSifTrustTierV1::T2 {
        return Err(format!(
            "attestation verification report tier {} cannot satisfy enforced provenance",
            report.verified_trust_tier.as_str()
        ));
    }
    if entry.canonical_url != report.subject_canonical_url {
        return Ok(false);
    }
    if entry.sif_hash != report.subject_sif_hash {
        return Err(format!(
            "attestation verification report subject hash {} does not match lock entry {}",
            report.subject_sif_hash.as_str(),
            entry.sif_hash.as_str()
        ));
    }
    if !lock_entry_has_compatible_attestation_reference_v1(
        entry,
        report.kind.as_str(),
        report.reference.as_str(),
    ) {
        return Err(format!(
            "attestation verification report reference '{}' was not recorded with a compatible kind for lock entry {}",
            report.reference, entry.canonical_url
        ));
    }

    let verification = OmenaSifAttestationVerificationV1 {
        kind: report.kind.clone(),
        reference: report.reference.clone(),
        verifier: report.verifier.clone(),
        verified_trust_tier: report.verified_trust_tier,
        verified_tlog_integrated_time: report.verified_tlog_integrated_time,
        sigstore_verification_policy: report.sigstore_verification_policy.clone(),
        certificate_issuer: report.certificate_issuer.clone(),
        certificate_identity: report.certificate_identity.clone(),
        attestation_statement: report.attestation_statement.clone(),
    };
    validate_attestation_verification_subject_for_lock_entry_v1(entry, &verification)?;
    let mut verifications = entry
        .attestation_verifications
        .iter()
        .cloned()
        .collect::<std::collections::BTreeSet<_>>();
    verifications.insert(verification);
    entry.attestation_verifications = verifications.into_iter().collect();
    if entry.trust_tier < report.verified_trust_tier {
        entry.trust_tier = report.verified_trust_tier;
    }
    Ok(true)
}

fn validate_omena_sif_attestation_verification_report_v1(
    report: &OmenaSifAttestationVerificationReportV1,
) -> Result<(), String> {
    if report.schema_version != OMENA_SIF_ATTESTATION_VERIFICATION_REPORT_SCHEMA_VERSION_V1 {
        return Err(format!(
            "unsupported attestation verification report schemaVersion '{}'; expected {}",
            report.schema_version, OMENA_SIF_ATTESTATION_VERIFICATION_REPORT_SCHEMA_VERSION_V1
        ));
    }
    if report.product != OMENA_SIF_ATTESTATION_VERIFICATION_REPORT_PRODUCT_V1 {
        return Err(format!(
            "unsupported attestation verification report product '{}'; expected {}",
            report.product, OMENA_SIF_ATTESTATION_VERIFICATION_REPORT_PRODUCT_V1
        ));
    }
    for (field, value) in [
        ("kind", report.kind.as_str()),
        ("reference", report.reference.as_str()),
        ("verifier", report.verifier.as_str()),
        ("subjectCanonicalUrl", report.subject_canonical_url.as_str()),
    ] {
        if value.trim().is_empty() {
            return Err(format!(
                "attestation verification report field {field} must not be empty"
            ));
        }
    }
    for (field, value) in [
        ("certificateIssuer", report.certificate_issuer.as_ref()),
        ("certificateIdentity", report.certificate_identity.as_ref()),
    ] {
        if value.is_some_and(|value| value.trim().is_empty()) {
            return Err(format!(
                "attestation verification report field {field} must not be empty when present"
            ));
        }
    }
    if report
        .verified_tlog_integrated_time
        .is_some_and(|integrated_time| integrated_time <= 0)
    {
        return Err(
            "attestation verification report field verifiedTlogIntegratedTime must be positive when present"
                .to_string(),
        );
    }
    if let Some(policy) = report.sigstore_verification_policy.as_ref() {
        validate_sigstore_verification_policy_v1(policy)?;
    }
    if let Some(statement) = report.attestation_statement.as_ref() {
        validate_attestation_statement_v1(statement)?;
    }
    validate_attestation_verification_for_trust_tier_v1(&OmenaSifAttestationVerificationV1 {
        kind: report.kind.clone(),
        reference: report.reference.clone(),
        verifier: report.verifier.clone(),
        verified_trust_tier: report.verified_trust_tier,
        verified_tlog_integrated_time: report.verified_tlog_integrated_time,
        sigstore_verification_policy: report.sigstore_verification_policy.clone(),
        certificate_issuer: report.certificate_issuer.clone(),
        certificate_identity: report.certificate_identity.clone(),
        attestation_statement: report.attestation_statement.clone(),
    })?;
    Ok(())
}

fn validate_sigstore_verification_policy_v1(
    policy: &OmenaSifSigstoreVerificationPolicyV1,
) -> Result<(), String> {
    if policy.trusted_root.trim().is_empty() {
        return Err(
            "attestation verification report sigstoreVerificationPolicy.trustedRoot must not be empty"
                .to_string(),
        );
    }
    if !policy.transparency_log
        || !policy.timestamp
        || !policy.certificate_chain
        || !policy.signed_certificate_timestamp
    {
        return Err(
            "attestation verification report sigstoreVerificationPolicy must require transparency log, timestamp, certificate chain, and signed certificate timestamp verification"
                .to_string(),
        );
    }
    Ok(())
}

fn validate_attestation_statement_v1(
    statement: &OmenaSifAttestationStatementV1,
) -> Result<(), String> {
    for (field, value) in [
        ("statementType", statement.statement_type.as_ref()),
        ("predicateType", statement.predicate_type.as_ref()),
        ("sourceRepository", statement.source_repository.as_ref()),
        ("sourceRef", statement.source_ref.as_ref()),
        ("sourceCommit", statement.source_commit.as_ref()),
        ("builderId", statement.builder_id.as_ref()),
        ("buildType", statement.build_type.as_ref()),
    ] {
        if value.is_some_and(|value| value.trim().is_empty()) {
            return Err(format!(
                "attestation statement field {field} must not be empty when present"
            ));
        }
    }
    if statement
        .subject_names
        .iter()
        .any(|subject| subject.trim().is_empty())
    {
        return Err(
            "attestation statement field subjectNames must not contain empty values".to_string(),
        );
    }
    for digest in &statement.subject_digests {
        if digest.name.trim().is_empty()
            || digest.algorithm.trim().is_empty()
            || digest.digest.trim().is_empty()
        {
            return Err(
                "attestation statement field subjectDigests must not contain empty name, algorithm, or digest values"
                    .to_string(),
            );
        }
    }
    Ok(())
}

fn validate_attestation_verification_for_trust_tier_v1(
    verification: &OmenaSifAttestationVerificationV1,
) -> Result<(), String> {
    for (field, value) in [
        ("kind", verification.kind.as_str()),
        ("reference", verification.reference.as_str()),
        ("verifier", verification.verifier.as_str()),
    ] {
        if value.trim().is_empty() {
            return Err(format!(
                "attestation verification field {field} must not be empty"
            ));
        }
    }
    let requires_sigstore_evidence =
        attestation_verification_requires_sigstore_evidence_v1(verification);
    if verification.verified_trust_tier >= OmenaSifTrustTierV1::T2 {
        if !verification
            .kind
            .starts_with(OMENA_SIF_PUBLISHED_ATTESTATION_KIND_PREFIX_V1)
        {
            return Err(format!(
                "elevated SIF provenance requires kind omena-toolchain.*, got {}",
                verification.kind
            ));
        }
        if verification.certificate_issuer.as_deref()
            != Some(OMENA_SIF_PUBLISHED_ATTESTATION_CERTIFICATE_ISSUER_V1)
        {
            return Err(format!(
                "elevated SIF provenance requires the Omena CI OIDC certificateIssuer {}",
                OMENA_SIF_PUBLISHED_ATTESTATION_CERTIFICATE_ISSUER_V1
            ));
        }
        if verification.certificate_identity.as_deref()
            != Some(OMENA_SIF_PUBLISHED_ATTESTATION_CERTIFICATE_IDENTITY_V1)
        {
            return Err(format!(
                "elevated SIF provenance requires the Omena keyless workflow certificateIdentity {}",
                OMENA_SIF_PUBLISHED_ATTESTATION_CERTIFICATE_IDENTITY_V1
            ));
        }
    }
    if let Some(policy) = verification.sigstore_verification_policy.as_ref() {
        validate_sigstore_verification_policy_v1(policy)?;
    } else if requires_sigstore_evidence {
        return Err(
            "attestation verification with sigstore evidence requires sigstoreVerificationPolicy"
                .to_string(),
        );
    }
    for (field, value) in [
        (
            "certificateIssuer",
            verification.certificate_issuer.as_ref(),
        ),
        (
            "certificateIdentity",
            verification.certificate_identity.as_ref(),
        ),
    ] {
        if value.is_some_and(|value| value.trim().is_empty()) {
            return Err(format!(
                "attestation verification field {field} must not be empty when present"
            ));
        }
    }
    if requires_sigstore_evidence
        && verification
            .certificate_issuer
            .as_deref()
            .is_none_or(|issuer| issuer.trim().is_empty())
    {
        return Err(
            "attestation verification with sigstore evidence requires certificateIssuer"
                .to_string(),
        );
    }
    if requires_sigstore_evidence && verification.verified_tlog_integrated_time.is_none() {
        return Err(
            "attestation verification with sigstore evidence requires verifiedTlogIntegratedTime"
                .to_string(),
        );
    }
    if attestation_verification_requires_provenance_statement_v1(verification) {
        let statement = verification.attestation_statement.as_ref().ok_or_else(|| {
            "attestation verification with provenance evidence requires attestationStatement"
                .to_string()
        })?;
        validate_attestation_provenance_statement_claims_v1(statement)?;
    } else if let Some(statement) = verification.attestation_statement.as_ref() {
        validate_attestation_statement_v1(statement)?;
    }
    Ok(())
}

fn attestation_verification_requires_sigstore_evidence_v1(
    verification: &OmenaSifAttestationVerificationV1,
) -> bool {
    verification.verifier == "sigstore-verify"
        || verification.kind == "sigstore-bundle"
        || verification.kind.ends_with(".sigstore")
}

fn attestation_verification_requires_provenance_statement_v1(
    verification: &OmenaSifAttestationVerificationV1,
) -> bool {
    verification.kind.starts_with("npm-provenance.")
        || verification.kind.starts_with("omena-toolchain.")
}

fn validate_attestation_provenance_statement_claims_v1(
    statement: &OmenaSifAttestationStatementV1,
) -> Result<(), String> {
    validate_attestation_statement_v1(statement)?;
    match statement.statement_type.as_deref() {
        Some(IN_TOTO_STATEMENT_TYPE_V1) => {}
        Some(statement_type) => {
            return Err(format!(
                "attestation verification provenance statementType must be {IN_TOTO_STATEMENT_TYPE_V1}, got {statement_type}"
            ));
        }
        None => {
            return Err(
                "attestation verification provenance statement requires statementType".to_string(),
            );
        }
    }
    match statement.predicate_type.as_deref() {
        Some(SLSA_PROVENANCE_PREDICATE_TYPE_V1) => {}
        Some(predicate_type) => {
            return Err(format!(
                "attestation verification provenance predicateType must be {SLSA_PROVENANCE_PREDICATE_TYPE_V1}, got {predicate_type}"
            ));
        }
        None => {
            return Err(
                "attestation verification provenance statement requires predicateType".to_string(),
            );
        }
    }
    for (field, value) in [
        ("sourceRepository", statement.source_repository.as_ref()),
        ("sourceRef", statement.source_ref.as_ref()),
        ("sourceCommit", statement.source_commit.as_ref()),
        ("builderId", statement.builder_id.as_ref()),
        ("buildType", statement.build_type.as_ref()),
    ] {
        if value.is_none() {
            return Err(format!(
                "attestation verification provenance statement requires {field}"
            ));
        }
    }
    if statement.subject_names.is_empty() {
        return Err(
            "attestation verification provenance statement requires subjectNames".to_string(),
        );
    }
    if statement.subject_digests.is_empty() {
        return Err(
            "attestation verification provenance statement requires subjectDigests".to_string(),
        );
    }
    Ok(())
}

pub fn validate_omena_sif_attestation_verification_v1(
    verification: &OmenaSifAttestationVerificationV1,
) -> Result<(), String> {
    validate_attestation_verification_for_trust_tier_v1(verification)
}

pub fn validate_omena_sif_lock_entry_attestation_verification_v1(
    entry: &OmenaLockSifEntryV1,
    verification: &OmenaSifAttestationVerificationV1,
) -> Result<(), String> {
    validate_attestation_verification_for_trust_tier_v1(verification)?;
    validate_attestation_verification_subject_for_lock_entry_v1(entry, verification)?;
    if lock_entry_has_compatible_attestation_reference_v1(
        entry,
        verification.kind.as_str(),
        verification.reference.as_str(),
    ) {
        Ok(())
    } else {
        Err(format!(
            "attestation verification reference '{}' is not backed by a compatible attestation reference",
            verification.reference
        ))
    }
}

fn validate_attestation_verification_subject_for_lock_entry_v1(
    entry: &OmenaLockSifEntryV1,
    verification: &OmenaSifAttestationVerificationV1,
) -> Result<(), String> {
    if !attestation_verification_requires_sif_subject_binding_v1(verification) {
        return Ok(());
    }
    let statement = verification
        .attestation_statement
        .as_ref()
        .ok_or_else(|| "elevated SIF provenance requires attestationStatement".to_string())?;
    if attestation_statement_binds_published_subject_v1(
        statement,
        entry,
        verification.verified_trust_tier,
    ) {
        return Ok(());
    }
    Err(format!(
        "elevated SIF provenance statement must bind the canonical published subject for '{}' in subjectNames and subjectDigests",
        entry.canonical_url
    ))
}

fn attestation_verification_requires_sif_subject_binding_v1(
    verification: &OmenaSifAttestationVerificationV1,
) -> bool {
    verification.verified_trust_tier >= OmenaSifTrustTierV1::T2
        && verification.kind.starts_with("omena-toolchain.")
}

fn attestation_statement_binds_published_subject_v1(
    statement: &OmenaSifAttestationStatementV1,
    entry: &OmenaLockSifEntryV1,
    trust_tier: OmenaSifTrustTierV1,
) -> bool {
    let subject = OmenaSifPublishedAttestationSubjectV1 {
        schema_version: OMENA_SIF_PUBLISHED_ATTESTATION_SUBJECT_SCHEMA_VERSION_V1.to_string(),
        product: OMENA_SIF_PUBLISHED_ATTESTATION_SUBJECT_PRODUCT_V1.to_string(),
        canonical_url: entry.canonical_url.clone(),
        trust_tier,
        sif_hash: entry.sif_hash.clone(),
    };
    let Ok(subject_json) = write_omena_sif_published_attestation_subject_json_v1(&subject) else {
        return false;
    };
    let expected_sha256 = Sha256::digest(subject_json.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    statement.subject_digests.iter().any(|digest| {
        digest.name.ends_with(".attestation-subject.json")
            && digest.algorithm.eq_ignore_ascii_case("sha256")
            && digest.digest.eq_ignore_ascii_case(expected_sha256.as_str())
            && statement
                .subject_names
                .iter()
                .any(|name| name == &digest.name)
    })
}

fn lock_entry_has_compatible_attestation_reference_v1(
    entry: &OmenaLockSifEntryV1,
    verification_kind: &str,
    verification_reference: &str,
) -> bool {
    entry.attestation_references.iter().any(|reference| {
        reference.reference == verification_reference
            && attestation_reference_kind_satisfies_verification_kind_v1(
                reference.kind.as_str(),
                verification_kind,
            )
    })
}

fn attestation_reference_kind_satisfies_verification_kind_v1(
    reference_kind: &str,
    verification_kind: &str,
) -> bool {
    if reference_kind == verification_kind {
        return true;
    }
    if verification_kind.starts_with("npm-provenance.") {
        return matches!(reference_kind, "npm-provenance" | "npm-provenance.url");
    }
    if verification_kind.starts_with("omena-toolchain.") {
        return reference_kind == "sigstore-bundle"
            || reference_kind.starts_with("omena-toolchain.");
    }
    false
}

pub fn collect_omena_sif_npm_provenance_attestation_references_v1(
    source: &str,
) -> Result<Vec<OmenaSifAttestationReferenceV1>, serde_json::Error> {
    let value = serde_json::from_str::<Value>(source)?;
    let mut references = std::collections::BTreeSet::new();
    collect_npm_metadata_provenance_references_v1(&value, &mut references);
    Ok(references.into_iter().collect())
}

pub fn apply_omena_sif_npm_provenance_references_to_lock_entry_v1(
    entry: &mut OmenaLockSifEntryV1,
    references: &[OmenaSifAttestationReferenceV1],
) -> usize {
    let mut existing = entry
        .attestation_references
        .iter()
        .cloned()
        .collect::<std::collections::BTreeSet<_>>();
    let before = existing.len();
    existing.extend(references.iter().cloned());
    entry.attestation_references = existing.into_iter().collect();
    entry.attestation_references.len().saturating_sub(before)
}

pub fn omena_lock_entry_has_verified_attestation_for_tier_v1(
    entry: &OmenaLockSifEntryV1,
    minimum_tier: OmenaSifTrustTierV1,
) -> bool {
    minimum_tier <= OmenaSifTrustTierV1::T1
        || entry.attestation_verifications.iter().any(|verification| {
            verification.verified_trust_tier >= minimum_tier
                && validate_omena_sif_lock_entry_attestation_verification_v1(entry, verification)
                    .is_ok()
        })
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaSifProvenanceAdvisoryReportV1 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub enforcement: &'static str,
    pub network_access: &'static str,
    pub entries: Vec<OmenaSifProvenanceAdvisoryEntryV1>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaSifProvenanceAdvisoryEntryV1 {
    pub canonical_url: String,
    pub trust_tier: OmenaSifTrustTierV1,
    pub attestation_reference_count: usize,
    pub recorded_attestation_verification_count: usize,
    pub attestation_verification_count: usize,
    pub invalid_attestation_verification_count: usize,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub attestation_verification_policies: Vec<OmenaSifAttestationVerificationPolicyV1>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub invalid_attestation_verification_issues: Vec<OmenaSifInvalidAttestationVerificationIssueV1>,
    pub advisory_message: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaSifAttestationVerificationPolicyV1 {
    pub kind: String,
    pub reference: String,
    pub verifier: String,
    pub verified_trust_tier: OmenaSifTrustTierV1,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verified_tlog_integrated_time: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sigstore_verification_policy: Option<OmenaSifSigstoreVerificationPolicyV1>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub certificate_issuer: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub certificate_identity: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attestation_statement: Option<OmenaSifAttestationStatementV1>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaSifInvalidAttestationVerificationIssueV1 {
    pub kind: String,
    pub reference: String,
    pub verifier: String,
    pub verified_trust_tier: OmenaSifTrustTierV1,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaLockVerificationReportV1 {
    pub lockfile_version: String,
    pub frozen: bool,
    pub verified: bool,
    pub entries_checked: usize,
    pub issues: Vec<OmenaLockVerificationIssueV1>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaLockVerificationIssueV1 {
    pub canonical_url: String,
    pub sif_path: String,
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct OmenaSifInterfaceHashInputV1<'a> {
    sif_version: &'a str,
    toolchain_id: &'a str,
    exports: &'a OmenaSifExportsV1,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct OmenaSifTransitiveHashInputV1<'a> {
    sif_version: &'a str,
    interface_hash: &'a OmenaSifDigestV1,
    dependencies: Vec<OmenaSifDependencyInterfaceHashV1>,
}

pub fn compute_omena_sif_leaf_hash_v1(source_bytes: &[u8]) -> OmenaSifDigestV1 {
    OmenaSifDigestV1::from_blake3_bytes(source_bytes)
}

/// Computes the repository-wide stable address for a cache shard or
/// workspace partition. Only identity belongs in `identity_parts`; mutable
/// content stays inside the load-verified artifact stored at this address.
pub fn compute_omena_stable_cache_shard_address_v1(
    product: &str,
    identity_parts: &[&str],
) -> Result<OmenaSifDigestV1, serde_json::Error> {
    let input = serde_json::json!({
        "schemaVersion": "address-v1",
        "product": product,
        "identityParts": identity_parts,
    });
    let canonical_bytes = write_omena_canonical_json_bytes_v1(&input)?;
    Ok(compute_omena_sif_leaf_hash_v1(canonical_bytes.as_slice()))
}

pub fn compute_omena_sif_interface_hash_v1(
    toolchain_id: &str,
    exports: &OmenaSifExportsV1,
) -> Result<OmenaSifDigestV1, serde_json::Error> {
    let input = OmenaSifInterfaceHashInputV1 {
        sif_version: OMENA_SIF_VERSION_V1,
        toolchain_id,
        exports,
    };
    let canonical_bytes = write_omena_canonical_json_bytes_v1(&input)?;
    Ok(OmenaSifDigestV1::from_blake3_bytes(&canonical_bytes))
}

pub fn compute_omena_sif_transitive_hash_v1(
    interface_hash: &OmenaSifDigestV1,
    dependencies: &[OmenaSifDependencyInterfaceHashV1],
) -> Result<OmenaSifDigestV1, serde_json::Error> {
    let input = OmenaSifTransitiveHashInputV1 {
        sif_version: OMENA_SIF_VERSION_V1,
        interface_hash,
        dependencies: sorted_omena_sif_dependencies_v1(dependencies.to_vec()),
    };
    let canonical_bytes = write_omena_canonical_json_bytes_v1(&input)?;
    Ok(OmenaSifDigestV1::from_blake3_bytes(&canonical_bytes))
}

pub fn compute_omena_sif_fingerprint_chain_v1(
    source_bytes: &[u8],
    toolchain_id: &str,
    exports: &OmenaSifExportsV1,
    dependencies: &[OmenaSifDependencyInterfaceHashV1],
) -> Result<OmenaSifFingerprintChainV1, serde_json::Error> {
    let leaf_hash = compute_omena_sif_leaf_hash_v1(source_bytes);
    let interface_hash = compute_omena_sif_interface_hash_v1(toolchain_id, exports)?;
    let transitive_hash = compute_omena_sif_transitive_hash_v1(&interface_hash, dependencies)?;

    Ok(OmenaSifFingerprintChainV1 {
        hash_algorithm: OMENA_SIF_HASH_ALGORITHM_V1.to_string(),
        leaf_hash,
        interface_hash,
        transitive_hash,
    })
}

pub fn compute_omena_sif_artifact_hash_v1(
    sif: &OmenaSifV1,
) -> Result<OmenaSifDigestV1, serde_json::Error> {
    let canonical_bytes = write_omena_sif_json_v1(sif)?.into_bytes();
    Ok(OmenaSifDigestV1::from_blake3_bytes(&canonical_bytes))
}

pub fn build_omena_lock_sif_entry_v1(
    sif_path: impl Into<String>,
    sif: &OmenaSifV1,
) -> Result<OmenaLockSifEntryV1, serde_json::Error> {
    Ok(OmenaLockSifEntryV1 {
        canonical_url: sif.canonical_url.clone(),
        sif_path: sif_path.into(),
        sif_hash: compute_omena_sif_artifact_hash_v1(sif)?,
        interface_hash: sif.fingerprints.interface_hash.clone(),
        transitive_hash: sif.fingerprints.transitive_hash.clone(),
        trust_tier: OmenaSifTrustTierV1::T1,
        attestation_references: Vec::new(),
        attestation_verifications: Vec::new(),
    })
}

pub fn summarize_omena_sif_provenance_advisory_v1(
    lock: &OmenaLockV1,
) -> OmenaSifProvenanceAdvisoryReportV1 {
    let entries: Vec<_> = lock
        .entries
        .iter()
        .map(summarize_omena_sif_provenance_advisory_entry)
        .collect();
    OmenaSifProvenanceAdvisoryReportV1 {
        schema_version: "0",
        product: "omena-sif.provenance-advisory",
        enforcement: provenance_advisory_enforcement(&entries),
        network_access: "none",
        entries,
    }
}

fn summarize_omena_sif_provenance_advisory_entry(
    entry: &OmenaLockSifEntryV1,
) -> OmenaSifProvenanceAdvisoryEntryV1 {
    let mut attestation_verification_policies = Vec::new();
    let mut invalid_attestation_verification_issues = Vec::new();
    for verification in &entry.attestation_verifications {
        match validate_omena_sif_lock_entry_attestation_verification_v1(entry, verification) {
            Ok(()) => {
                attestation_verification_policies.push(OmenaSifAttestationVerificationPolicyV1 {
                    kind: verification.kind.clone(),
                    reference: verification.reference.clone(),
                    verifier: verification.verifier.clone(),
                    verified_trust_tier: verification.verified_trust_tier,
                    verified_tlog_integrated_time: verification.verified_tlog_integrated_time,
                    sigstore_verification_policy: verification.sigstore_verification_policy.clone(),
                    certificate_issuer: verification.certificate_issuer.clone(),
                    certificate_identity: verification.certificate_identity.clone(),
                    attestation_statement: verification.attestation_statement.clone(),
                });
            }
            Err(reason) => invalid_attestation_verification_issues.push(
                OmenaSifInvalidAttestationVerificationIssueV1 {
                    kind: verification.kind.clone(),
                    reference: verification.reference.clone(),
                    verifier: verification.verifier.clone(),
                    verified_trust_tier: verification.verified_trust_tier,
                    reason,
                },
            ),
        }
    }
    OmenaSifProvenanceAdvisoryEntryV1 {
        canonical_url: entry.canonical_url.clone(),
        trust_tier: entry.trust_tier,
        attestation_reference_count: entry.attestation_references.len(),
        recorded_attestation_verification_count: entry.attestation_verifications.len(),
        attestation_verification_count: attestation_verification_policies.len(),
        invalid_attestation_verification_count: invalid_attestation_verification_issues.len(),
        advisory_message: provenance_advisory_message(
            entry,
            attestation_verification_policies.len(),
            invalid_attestation_verification_issues.len(),
        ),
        attestation_verification_policies,
        invalid_attestation_verification_issues,
    }
}

fn provenance_advisory_enforcement(entries: &[OmenaSifProvenanceAdvisoryEntryV1]) -> &'static str {
    if entries
        .iter()
        .any(|entry| entry.attestation_verification_count > 0)
    {
        "lockVerifyTier2Tier3WhenRequested"
    } else if entries
        .iter()
        .any(|entry| entry.invalid_attestation_verification_count > 0)
    {
        "invalidRecordedAttestationEvidence"
    } else {
        "referenceOnlyAdvisory"
    }
}

pub fn read_omena_lock_json_v1(source: &str) -> Result<OmenaLockV1, serde_json::Error> {
    serde_json::from_str(source)
}

pub fn write_omena_lock_json_v1(lock: &OmenaLockV1) -> Result<String, serde_json::Error> {
    write_omena_canonical_json_string_v1(&OmenaLockV1::new_with_min_version(
        lock.entries.clone(),
        lock.omena_min_version.clone(),
    ))
}

pub fn verify_omena_lock_frozen_v1<F>(
    lock: &OmenaLockV1,
    load_sif_json: F,
) -> OmenaLockVerificationReportV1
where
    F: FnMut(&OmenaLockSifEntryV1) -> Result<String, String>,
{
    verify_omena_lock_frozen_with_runtime_version_v1(
        lock,
        OMENA_LOCK_CURRENT_MIN_VERSION_V1,
        load_sif_json,
    )
}

pub fn verify_omena_lock_frozen_with_runtime_version_v1<F>(
    lock: &OmenaLockV1,
    runtime_version: &str,
    mut load_sif_json: F,
) -> OmenaLockVerificationReportV1
where
    F: FnMut(&OmenaLockSifEntryV1) -> Result<String, String>,
{
    let mut issues = Vec::new();

    if let Some(required_version) = lock.omena_min_version.as_deref() {
        match compare_omena_semver_core_v1(runtime_version, required_version) {
            Some(std::cmp::Ordering::Less) => issues.push(OmenaLockVerificationIssueV1 {
                canonical_url: "omena.lock".to_string(),
                sif_path: "omena.lock".to_string(),
                code: "omenaMinVersionUnsupported".to_string(),
                message: format!(
                    "omena.lock requires omena >= {required_version}, but the running binary is {runtime_version}"
                ),
            }),
            Some(_) => {}
            None if runtime_version != required_version => issues.push(OmenaLockVerificationIssueV1 {
                canonical_url: "omena.lock".to_string(),
                sif_path: "omena.lock".to_string(),
                code: "omenaMinVersionUnparseable".to_string(),
                message: format!(
                    "omena.lock omenaMinVersion '{required_version}' cannot be compared with running binary version '{runtime_version}'"
                ),
            }),
            None => {}
        }
    }

    for entry in &lock.entries {
        let sif_json = match load_sif_json(entry) {
            Ok(sif_json) => sif_json,
            Err(error) => {
                push_omena_lock_issue_v1(&mut issues, entry, "loadFailed", error);
                continue;
            }
        };
        let sif = match read_omena_sif_json_v1(&sif_json) {
            Ok(sif) => sif,
            Err(error) => {
                push_omena_lock_issue_v1(
                    &mut issues,
                    entry,
                    "parseFailed",
                    format!("failed to parse SIF JSON: {error}"),
                );
                continue;
            }
        };
        let actual_sif_hash = match compute_omena_sif_artifact_hash_v1(&sif) {
            Ok(hash) => hash,
            Err(error) => {
                push_omena_lock_issue_v1(
                    &mut issues,
                    entry,
                    "hashFailed",
                    format!("failed to hash canonical SIF JSON: {error}"),
                );
                continue;
            }
        };

        if sif.canonical_url != entry.canonical_url {
            push_omena_lock_issue_v1(
                &mut issues,
                entry,
                "canonicalUrlMismatch",
                format!(
                    "lock expected {}, SIF declared {}",
                    entry.canonical_url, sif.canonical_url
                ),
            );
        }
        if actual_sif_hash != entry.sif_hash {
            push_omena_lock_issue_v1(
                &mut issues,
                entry,
                "sifHashMismatch",
                format!(
                    "lock expected {}, SIF canonical artifact hash is {}",
                    entry.sif_hash.as_str(),
                    actual_sif_hash.as_str()
                ),
            );
        }
        if sif.fingerprints.interface_hash != entry.interface_hash {
            push_omena_lock_issue_v1(
                &mut issues,
                entry,
                "interfaceHashMismatch",
                format!(
                    "lock expected {}, SIF interface hash is {}",
                    entry.interface_hash.as_str(),
                    sif.fingerprints.interface_hash.as_str()
                ),
            );
        }
        if sif.fingerprints.transitive_hash != entry.transitive_hash {
            push_omena_lock_issue_v1(
                &mut issues,
                entry,
                "transitiveHashMismatch",
                format!(
                    "lock expected {}, SIF transitive hash is {}",
                    entry.transitive_hash.as_str(),
                    sif.fingerprints.transitive_hash.as_str()
                ),
            );
        }
        for verification in &entry.attestation_verifications {
            if let Err(error) =
                validate_omena_sif_lock_entry_attestation_verification_v1(entry, verification)
            {
                push_omena_lock_issue_v1(
                    &mut issues,
                    entry,
                    "attestationVerificationInvalid",
                    format!(
                        "recorded attestation verification '{}' is invalid: {error}",
                        verification.reference
                    ),
                );
            }
        }
    }

    OmenaLockVerificationReportV1 {
        lockfile_version: lock.lockfile_version.clone(),
        frozen: true,
        verified: issues.is_empty(),
        entries_checked: lock.entries.len(),
        issues,
    }
}

fn compare_omena_semver_core_v1(left: &str, right: &str) -> Option<std::cmp::Ordering> {
    let left = parse_omena_semver_core_v1(left)?;
    let right = parse_omena_semver_core_v1(right)?;
    Some(left.cmp(&right))
}

fn parse_omena_semver_core_v1(version: &str) -> Option<(u64, u64, u64)> {
    let core = version.split(['-', '+']).next().unwrap_or(version);
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

pub fn read_omena_sif_json_v1(source: &str) -> Result<OmenaSifV1, serde_json::Error> {
    serde_json::from_str(source)
}

pub fn write_omena_sif_json_v1(sif: &OmenaSifV1) -> Result<String, serde_json::Error> {
    write_omena_canonical_json_string_v1(sif)
}

pub fn read_omena_lif_exports_json_v1(
    source: &str,
) -> Result<OmenaLifExportsV1, serde_json::Error> {
    serde_json::from_str(source)
}

pub fn write_omena_lif_exports_json_v1(
    exports: &OmenaLifExportsV1,
) -> Result<String, serde_json::Error> {
    write_omena_canonical_json_string_v1(exports)
}

pub fn write_omena_canonical_json_bytes_v1<T: Serialize>(
    value: &T,
) -> Result<Vec<u8>, serde_json::Error> {
    Ok(write_omena_canonical_json_string_v1(value)?.into_bytes())
}

pub fn write_omena_canonical_json_string_v1<T: Serialize>(
    value: &T,
) -> Result<String, serde_json::Error> {
    let value = serde_json::to_value(value)?;
    let mut output = String::new();
    write_canonical_json_value_v1(&value, &mut output)?;
    Ok(output)
}

fn sorted_omena_sif_dependencies_v1(
    mut dependencies: Vec<OmenaSifDependencyInterfaceHashV1>,
) -> Vec<OmenaSifDependencyInterfaceHashV1> {
    dependencies.sort_by(|left, right| {
        left.canonical_url
            .cmp(&right.canonical_url)
            .then(left.interface_hash.cmp(&right.interface_hash))
    });
    dependencies
}

fn sorted_omena_lock_entries_v1(mut entries: Vec<OmenaLockSifEntryV1>) -> Vec<OmenaLockSifEntryV1> {
    entries.sort_by(|left, right| {
        left.canonical_url
            .cmp(&right.canonical_url)
            .then(left.sif_path.cmp(&right.sif_path))
    });
    entries
}

fn default_omena_sif_trust_tier_v1() -> OmenaSifTrustTierV1 {
    OmenaSifTrustTierV1::T1
}

fn provenance_advisory_message(
    entry: &OmenaLockSifEntryV1,
    valid_attestation_verification_count: usize,
    invalid_attestation_verification_count: usize,
) -> &'static str {
    match entry.trust_tier {
        OmenaSifTrustTierV1::T0 => {
            "No enforced provenance verification is available for this SIF entry."
        }
        OmenaSifTrustTierV1::T1 => "T1 local lock verification is the enforced trust path.",
        OmenaSifTrustTierV1::T2 | OmenaSifTrustTierV1::T3
            if valid_attestation_verification_count > 0 =>
        {
            "Verified attestation evidence is recorded for this trust tier."
        }
        OmenaSifTrustTierV1::T2 | OmenaSifTrustTierV1::T3
            if invalid_attestation_verification_count > 0 =>
        {
            "Recorded attestation evidence is invalid; run omena lock verify --tier t2|t3 for details."
        }
        OmenaSifTrustTierV1::T2 | OmenaSifTrustTierV1::T3 => {
            "T2/T3 trust tiers require verified attestation evidence; references alone are advisory."
        }
    }
}

fn collect_npm_metadata_provenance_references_v1(
    value: &Value,
    references: &mut std::collections::BTreeSet<OmenaSifAttestationReferenceV1>,
) {
    if let Some(provenance) = value.pointer("/dist/attestations/provenance") {
        collect_npm_provenance_value_references_v1(provenance, references);
    }
    if let Some(provenance) = value.pointer("/attestations/provenance") {
        collect_npm_provenance_value_references_v1(provenance, references);
    }
    if let Some(versions) = value.get("versions").and_then(Value::as_object) {
        for version in versions.values() {
            collect_npm_metadata_provenance_references_v1(version, references);
        }
    }
}

fn collect_npm_provenance_value_references_v1(
    value: &Value,
    references: &mut std::collections::BTreeSet<OmenaSifAttestationReferenceV1>,
) {
    match value {
        Value::String(reference) if !reference.trim().is_empty() => {
            references.insert(OmenaSifAttestationReferenceV1 {
                kind: "npm-provenance".to_string(),
                reference: reference.trim().to_string(),
            });
        }
        Value::Array(values) => {
            for value in values {
                collect_npm_provenance_value_references_v1(value, references);
            }
        }
        Value::Object(object) => {
            let before = references.len();
            for key in ["url", "uri", "reference", "bundle", "provenance"] {
                if let Some(reference) = object.get(key).and_then(Value::as_str)
                    && !reference.trim().is_empty()
                {
                    references.insert(OmenaSifAttestationReferenceV1 {
                        kind: format!("npm-provenance.{key}"),
                        reference: reference.trim().to_string(),
                    });
                }
            }
            if references.len() == before
                && let Ok(reference) = serde_json::to_string(value)
            {
                references.insert(OmenaSifAttestationReferenceV1 {
                    kind: "npm-provenance.object".to_string(),
                    reference,
                });
            }
        }
        _ => {}
    }
}

fn push_omena_lock_issue_v1(
    issues: &mut Vec<OmenaLockVerificationIssueV1>,
    entry: &OmenaLockSifEntryV1,
    code: &str,
    message: String,
) {
    issues.push(OmenaLockVerificationIssueV1 {
        canonical_url: entry.canonical_url.clone(),
        sif_path: entry.sif_path.clone(),
        code: code.to_string(),
        message,
    });
}

fn write_canonical_json_value_v1(
    value: &Value,
    output: &mut String,
) -> Result<(), serde_json::Error> {
    match value {
        Value::Null => output.push_str("null"),
        Value::Bool(value) => output.push_str(if *value { "true" } else { "false" }),
        Value::Number(value) => output.push_str(&value.to_string()),
        Value::String(value) => output.push_str(&serde_json::to_string(value)?),
        Value::Array(values) => {
            output.push('[');
            for (index, value) in values.iter().enumerate() {
                if index > 0 {
                    output.push(',');
                }
                write_canonical_json_value_v1(value, output)?;
            }
            output.push(']');
        }
        Value::Object(map) => {
            output.push('{');
            let mut entries: Vec<_> = map.iter().collect();
            entries.sort_by_key(|(key, _)| *key);
            for (index, (key, value)) in entries.into_iter().enumerate() {
                if index > 0 {
                    output.push(',');
                }
                output.push_str(&serde_json::to_string(key)?);
                output.push(':');
                write_canonical_json_value_v1(value, output)?;
            }
            output.push('}');
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::collections::BTreeMap;

    #[test]
    fn sif_location_spelling_normalization_is_shared_across_local_alias_forms() {
        assert_eq!(
            normalize_omena_sif_location_spelling_v1(r"node_modules\@fixture\tokens\index.scss"),
            "node_modules/@fixture/tokens/index.scss"
        );
        assert_eq!(
            normalize_omena_sif_location_spelling_v1(
                r"file:///workspace/node_modules\@fixture/tokens\index.scss"
            ),
            "/workspace/node_modules/@fixture/tokens/index.scss"
        );
        assert_eq!(
            normalize_omena_sif_location_spelling_v1("https://cdn.example/tokens.scss"),
            "https://cdn.example/tokens.scss"
        );
    }

    #[test]
    fn stable_cache_shard_address_preserves_the_existing_recipe() -> Result<(), serde_json::Error> {
        let product = "omena-lsp-server.workspace-cache-root";
        let identity_parts = ["file:///workspace", "src/App.tsx"];
        let legacy_input = json!({
            "schemaVersion": "address-v1",
            "product": product,
            "identityParts": identity_parts,
        });
        let legacy_bytes = write_omena_canonical_json_bytes_v1(&legacy_input)?;
        assert_eq!(
            compute_omena_stable_cache_shard_address_v1(product, &identity_parts)?,
            compute_omena_sif_leaf_hash_v1(legacy_bytes.as_slice())
        );
        Ok(())
    }

    #[test]
    fn schema_file_is_valid_json() -> Result<(), serde_json::Error> {
        let schema: Value = serde_json::from_str(OMENA_SIF_V1_SCHEMA_JSON)?;
        assert_eq!(
            schema.get("title").and_then(Value::as_str),
            Some("Omena Sass Interface File v1")
        );
        assert_eq!(
            schema.pointer("/$defs/source/properties/syntax/enum"),
            Some(&json!(["css", "scss", "sass", "less"]))
        );
        Ok(())
    }

    #[test]
    fn lif_exports_schema_file_is_valid_json() -> Result<(), serde_json::Error> {
        let schema: Value = serde_json::from_str(OMENA_LIF_EXPORTS_V1_SCHEMA_JSON)?;
        assert_eq!(
            schema.get("title").and_then(Value::as_str),
            Some("Omena Less Interface Exports v1")
        );
        assert_eq!(
            schema.pointer("/required"),
            Some(&json!([
                "variables",
                "mixins",
                "functions",
                "placeholders",
                "forwards",
                "lessVariables",
                "lessMixins",
                "lessDetachedRulesets"
            ]))
        );
        assert_eq!(
            schema.pointer("/properties/lessMixins/items/$ref"),
            Some(&json!("#/$defs/lessMixin"))
        );
        assert_eq!(
            schema.pointer("/$defs/lessDetachedRuleset/required"),
            Some(&json!(["name", "memberNames"]))
        );
        Ok(())
    }

    fn assert_attestation_statement_schema_preserves_statement_fields(
        schema: &Value,
        properties_pointer: &str,
        context: &str,
    ) -> Result<(), String> {
        let properties = schema
            .pointer(properties_pointer)
            .and_then(Value::as_object)
            .ok_or_else(|| format!("{context} must define attestation statement properties"))?;
        let required = schema
            .pointer(properties_pointer.trim_end_matches("/properties"))
            .and_then(|statement| statement.get("required"))
            .and_then(Value::as_array)
            .ok_or_else(|| format!("{context} must define attestation statement requirements"))?;
        for field in [
            "statementType",
            "predicateType",
            "sourceRepository",
            "sourceRef",
            "sourceCommit",
            "builderId",
            "buildType",
            "subjectNames",
            "subjectDigests",
        ] {
            assert!(
                required.contains(&Value::String(field.to_string())),
                "{context} attestation statement must require {field}"
            );
        }
        let statement_type = properties
            .get("statementType")
            .ok_or_else(|| format!("{context} must preserve statementType"))?;
        assert_eq!(
            statement_type.get("type").and_then(Value::as_str),
            Some("string"),
            "{context} statementType must remain a string"
        );
        let subject_digest = properties
            .get("subjectDigests")
            .ok_or_else(|| format!("{context} must preserve subjectDigests"))?;
        let item_properties = subject_digest
            .pointer("/items/properties")
            .and_then(Value::as_object)
            .ok_or_else(|| format!("{context} subjectDigests must define item properties"))?;
        for field in ["name", "algorithm", "digest"] {
            assert!(
                item_properties.contains_key(field),
                "{context} subjectDigests must preserve field {field}"
            );
        }
        Ok(())
    }

    fn assert_schema_t3_requires_sha256_subject_digest(
        rule: &Value,
        context: &str,
    ) -> Result<(), String> {
        assert_eq!(
            rule.pointer("/if/properties/verifiedTrustTier/const")
                .and_then(Value::as_str),
            Some("t3"),
            "{context} rule must be the t3 conditional"
        );
        assert_eq!(
            rule.pointer(
                "/then/properties/attestationStatement/properties/subjectDigests/contains/properties/algorithm/const",
            )
            .and_then(Value::as_str),
            Some("sha256"),
            "{context} t3 evidence must require a sha256 subject digest"
        );
        Ok(())
    }

    #[test]
    fn lock_schema_file_is_valid_json() -> Result<(), String> {
        let schema: Value =
            serde_json::from_str(OMENA_LOCK_V1_SCHEMA_JSON).map_err(|error| error.to_string())?;
        assert_eq!(
            schema.get("title").and_then(Value::as_str),
            Some("Omena Lockfile v1")
        );
        let verification_properties = schema
            .pointer("/$defs/attestationVerification/properties")
            .and_then(Value::as_object)
            .ok_or_else(|| {
                "lock schema must define attestation verification properties".to_string()
            })?;
        for field in [
            "verifiedTlogIntegratedTime",
            "sigstoreVerificationPolicy",
            "certificateIssuer",
            "certificateIdentity",
            "attestationStatement",
        ] {
            assert!(
                verification_properties.contains_key(field),
                "lock schema must preserve attestation verification field {field}"
            );
        }
        assert_attestation_statement_schema_preserves_statement_fields(
            &schema,
            "/$defs/attestationStatement/properties",
            "lock schema",
        )?;
        let all_of = schema
            .pointer("/$defs/attestationVerification/allOf")
            .and_then(Value::as_array)
            .ok_or_else(|| {
                "lock schema must encode conditional verification requirements".to_string()
            })?;
        assert!(
            all_of.iter().any(|rule| {
                rule.pointer("/if/properties/verifier/const")
                    .and_then(Value::as_str)
                    == Some("sigstore-verify")
                    && rule
                        .pointer("/then/required")
                        .and_then(Value::as_array)
                        .is_some_and(|required| {
                            required
                                .contains(&Value::String("sigstoreVerificationPolicy".to_string()))
                                && required
                                    .contains(&Value::String("certificateIssuer".to_string()))
                                && required.contains(&Value::String(
                                    "verifiedTlogIntegratedTime".to_string(),
                                ))
                        })
            }),
            "lock schema sigstore-verify evidence must require policy, issuer, and log time"
        );
        assert!(
            all_of.iter().any(|rule| {
                rule.pointer("/if/properties/kind/pattern")
                    .and_then(Value::as_str)
                    == Some("(^sigstore-bundle$|\\.sigstore$)")
                    && rule
                        .pointer("/then/required")
                        .and_then(Value::as_array)
                        .is_some_and(|required| {
                            required
                                .contains(&Value::String("sigstoreVerificationPolicy".to_string()))
                                && required
                                    .contains(&Value::String("certificateIssuer".to_string()))
                                && required.contains(&Value::String(
                                    "verifiedTlogIntegratedTime".to_string(),
                                ))
                        })
            }),
            "lock schema sigstore evidence kinds must require policy, issuer, and log time"
        );
        let t3_rule = all_of
            .iter()
            .find(|rule| {
                rule.pointer("/if/properties/verifiedTrustTier/const")
                    .and_then(Value::as_str)
                    == Some("t3")
            })
            .ok_or_else(|| "lock schema must define a t3 conditional rule".to_string())?;
        assert_schema_t3_requires_sha256_subject_digest(t3_rule, "lock schema")?;
        Ok(())
    }

    #[test]
    fn attestation_verification_report_schema_file_is_valid_json() -> Result<(), String> {
        let schema: Value =
            serde_json::from_str(OMENA_SIF_ATTESTATION_VERIFICATION_REPORT_V1_SCHEMA_JSON)
                .map_err(|error| error.to_string())?;
        assert_eq!(
            schema.get("title").and_then(Value::as_str),
            Some("Omena SIF Attestation Verification Report v1")
        );
        assert_eq!(
            schema.pointer("/properties/product/const"),
            Some(&Value::String(
                OMENA_SIF_ATTESTATION_VERIFICATION_REPORT_PRODUCT_V1.to_string()
            ))
        );
        assert_eq!(
            schema.pointer("/properties/schemaVersion/const"),
            Some(&Value::String(
                OMENA_SIF_ATTESTATION_VERIFICATION_REPORT_SCHEMA_VERSION_V1.to_string()
            ))
        );
        let report_properties = schema
            .pointer("/properties")
            .and_then(Value::as_object)
            .ok_or_else(|| "attestation report schema must define properties".to_string())?;
        assert!(
            report_properties.contains_key("attestationStatement"),
            "attestation report schema must preserve statement claim summary"
        );
        assert_attestation_statement_schema_preserves_statement_fields(
            &schema,
            "/$defs/attestationStatement/properties",
            "attestation report schema",
        )?;
        let all_of = schema
            .pointer("/allOf")
            .and_then(Value::as_array)
            .ok_or_else(|| {
                "attestation report schema must encode conditional policy requirements".to_string()
            })?;
        assert!(
            all_of.iter().any(|rule| {
                rule.pointer("/if/properties/verifier/const")
                    .and_then(Value::as_str)
                    == Some("sigstore-verify")
                    && rule
                        .pointer("/then/required")
                        .and_then(Value::as_array)
                        .is_some_and(|required| {
                            required
                                .contains(&Value::String("sigstoreVerificationPolicy".to_string()))
                                && required
                                    .contains(&Value::String("certificateIssuer".to_string()))
                                && required.contains(&Value::String(
                                    "verifiedTlogIntegratedTime".to_string(),
                                ))
                        })
            }),
            "sigstore-verify reports must require policy, issuer, and log time"
        );
        assert!(
            all_of.iter().any(|rule| {
                rule.pointer("/if/properties/kind/pattern")
                    .and_then(Value::as_str)
                    == Some("(^sigstore-bundle$|\\.sigstore$)")
                    && rule
                        .pointer("/then/required")
                        .and_then(Value::as_array)
                        .is_some_and(|required| {
                            required
                                .contains(&Value::String("sigstoreVerificationPolicy".to_string()))
                                && required
                                    .contains(&Value::String("certificateIssuer".to_string()))
                                && required.contains(&Value::String(
                                    "verifiedTlogIntegratedTime".to_string(),
                                ))
                        })
            }),
            "sigstore report evidence kinds must require policy, issuer, and log time"
        );
        assert!(
            all_of.iter().any(|rule| {
                rule.pointer("/if/properties/verifiedTrustTier/const")
                    .and_then(Value::as_str)
                    == Some("t3")
                    && rule
                        .pointer("/then/properties/kind/pattern")
                        .and_then(Value::as_str)
                        == Some("^omena-toolchain\\.")
            }),
            "t3 reports must require omena-toolchain evidence"
        );
        let t3_rule = all_of
            .iter()
            .find(|rule| {
                rule.pointer("/if/properties/verifiedTrustTier/const")
                    .and_then(Value::as_str)
                    == Some("t3")
            })
            .ok_or_else(|| {
                "attestation report schema must define a t3 conditional rule".to_string()
            })?;
        assert_schema_t3_requires_sha256_subject_digest(t3_rule, "attestation report schema")?;
        Ok(())
    }

    #[test]
    fn provenance_advisory_report_schema_file_is_valid_json() -> Result<(), String> {
        let schema: Value =
            serde_json::from_str(OMENA_SIF_PROVENANCE_ADVISORY_REPORT_V0_SCHEMA_JSON)
                .map_err(|error| error.to_string())?;
        assert_eq!(
            schema.get("title").and_then(Value::as_str),
            Some("Omena SIF Provenance Advisory Report v0")
        );
        assert_eq!(
            schema.pointer("/properties/product/const"),
            Some(&Value::String("omena-sif.provenance-advisory".to_string()))
        );
        assert_eq!(
            schema.pointer("/properties/schemaVersion/const"),
            Some(&Value::String("0".to_string()))
        );
        let enforcement = schema
            .pointer("/properties/enforcement/enum")
            .and_then(Value::as_array)
            .ok_or_else(|| {
                "provenance advisory schema must enumerate enforcement states".to_string()
            })?;
        assert!(
            enforcement.contains(&Value::String(
                "invalidRecordedAttestationEvidence".to_string()
            )),
            "provenance advisory schema must expose invalid recorded evidence"
        );
        let entry_properties = schema
            .pointer("/$defs/advisoryEntry/properties")
            .and_then(Value::as_object)
            .ok_or_else(|| {
                "provenance advisory schema must define advisory entry properties".to_string()
            })?;
        for field in [
            "recordedAttestationVerificationCount",
            "attestationVerificationCount",
            "invalidAttestationVerificationCount",
            "attestationVerificationPolicies",
            "invalidAttestationVerificationIssues",
        ] {
            assert!(
                entry_properties.contains_key(field),
                "provenance advisory schema must preserve field {field}"
            );
        }
        let policy_properties = schema
            .pointer("/$defs/attestationVerificationPolicy/properties")
            .and_then(Value::as_object)
            .ok_or_else(|| {
                "provenance advisory schema must define verification policy properties".to_string()
            })?;
        assert!(
            policy_properties.contains_key("attestationStatement"),
            "provenance advisory schema must preserve statement claim summary"
        );
        assert_attestation_statement_schema_preserves_statement_fields(
            &schema,
            "/$defs/attestationStatement/properties",
            "provenance advisory schema",
        )?;
        let all_of = schema
            .pointer("/$defs/attestationVerificationPolicy/allOf")
            .and_then(Value::as_array)
            .ok_or_else(|| {
                "provenance advisory schema must encode conditional policy requirements".to_string()
            })?;
        let t3_rule = all_of
            .iter()
            .find(|rule| {
                rule.pointer("/if/properties/verifiedTrustTier/const")
                    .and_then(Value::as_str)
                    == Some("t3")
            })
            .ok_or_else(|| {
                "provenance advisory schema must define a t3 conditional rule".to_string()
            })?;
        assert_schema_t3_requires_sha256_subject_digest(t3_rule, "provenance advisory schema")?;
        Ok(())
    }

    #[test]
    fn canonical_json_sorts_object_keys_recursively() -> Result<(), serde_json::Error> {
        let value = json!({
            "z": 1,
            "a": {
                "d": true,
                "b": ["x", { "y": null, "c": 2 }]
            }
        });

        assert_eq!(
            write_omena_canonical_json_string_v1(&value)?,
            r#"{"a":{"b":["x",{"c":2,"y":null}],"d":true},"z":1}"#
        );
        Ok(())
    }

    #[test]
    fn leaf_hash_tracks_source_bytes_with_algorithm_tag() {
        let first = compute_omena_sif_leaf_hash_v1(b"$color: red;");
        let second = compute_omena_sif_leaf_hash_v1(b"$color: blue;");

        assert_ne!(first, second);
        assert!(first.as_str().starts_with("blake3:"));
        assert_eq!(first.as_str().len(), "blake3:".len() + 64);
    }

    #[test]
    fn interface_hash_ignores_source_bytes_and_urls() -> Result<(), serde_json::Error> {
        let exports = fixture_exports();
        let first = compute_omena_sif_interface_hash_v1("omena-sifgen@0.1", &exports)?;
        let second = OmenaSifV1::from_static_exports(
            "pkg:a/_tokens.scss",
            fixture_generator(),
            fixture_source(),
            exports.clone(),
            Vec::new(),
            b"$color: red;",
        )?
        .fingerprints
        .interface_hash;
        let third = OmenaSifV1::from_static_exports(
            "pkg:b/_tokens.scss",
            fixture_generator(),
            fixture_source(),
            exports,
            Vec::new(),
            b"$color: blue;",
        )?
        .fingerprints
        .interface_hash;

        assert_eq!(first, second);
        assert_eq!(second, third);
        Ok(())
    }

    #[test]
    fn transitive_hash_sorts_dependencies_before_hashing() -> Result<(), serde_json::Error> {
        let interface_hash = OmenaSifDigestV1::from_blake3_bytes(b"self-interface");
        let first = vec![
            OmenaSifDependencyInterfaceHashV1 {
                canonical_url: "pkg:z/_index.scss".to_string(),
                interface_hash: OmenaSifDigestV1::from_blake3_bytes(b"z"),
            },
            OmenaSifDependencyInterfaceHashV1 {
                canonical_url: "pkg:a/_index.scss".to_string(),
                interface_hash: OmenaSifDigestV1::from_blake3_bytes(b"a"),
            },
        ];
        let second = vec![first[1].clone(), first[0].clone()];

        assert_eq!(
            compute_omena_sif_transitive_hash_v1(&interface_hash, &first)?,
            compute_omena_sif_transitive_hash_v1(&interface_hash, &second)?
        );
        Ok(())
    }

    #[test]
    fn sif_json_round_trips_through_canonical_writer() -> Result<(), serde_json::Error> {
        let sif = fixture_sif("pkg:design-system/_tokens.scss", b"$color: red !default;")?;

        let json = write_omena_sif_json_v1(&sif)?;
        let decoded = read_omena_sif_json_v1(&json)?;

        assert_eq!(decoded, sif);
        assert!(json.starts_with(r#"{"canonicalUrl":"pkg:design-system/_tokens.scss","#));
        Ok(())
    }

    #[test]
    fn sif_json_round_trips_less_source_syntax() -> Result<(), serde_json::Error> {
        let mut sif = fixture_sif("pkg:design-system/tokens.less", b"@color: red;")?;
        sif.source.syntax = OmenaSifSourceSyntaxV1::Less;

        let json = write_omena_sif_json_v1(&sif)?;
        let decoded = read_omena_sif_json_v1(&json)?;

        assert_eq!(decoded.source.syntax, OmenaSifSourceSyntaxV1::Less);
        assert!(json.contains(r#""syntax":"less""#));
        Ok(())
    }

    #[test]
    fn sif_artifact_hash_tracks_canonical_sif_json() -> Result<(), serde_json::Error> {
        let first = fixture_sif("pkg:design-system/_tokens.scss", b"$color: red !default;")?;
        let mut second = first.clone();
        second.source.syntax = OmenaSifSourceSyntaxV1::Css;

        assert_ne!(
            compute_omena_sif_artifact_hash_v1(&first)?,
            compute_omena_sif_artifact_hash_v1(&second)?
        );
        Ok(())
    }

    #[test]
    fn lock_json_writer_sorts_entries_deterministically() -> Result<(), serde_json::Error> {
        let first = fixture_sif("pkg:z/_tokens.scss", b"$z: red;")?;
        let second = fixture_sif("pkg:a/_tokens.scss", b"$a: red;")?;
        let lock = OmenaLockV1 {
            lockfile_version: OMENA_SIF_VERSION_V1.to_string(),
            omena_min_version: Some("0.2.0".to_string()),
            entries: vec![
                build_omena_lock_sif_entry_v1("sif/z.sif.json", &first)?,
                build_omena_lock_sif_entry_v1("sif/a.sif.json", &second)?,
            ],
        };

        let json = write_omena_lock_json_v1(&lock)?;
        assert!(json.contains(r#""lockfileVersion":"1""#));
        assert!(json.contains(r#""omenaMinVersion":"0.2.0""#));
        assert!(
            json.find("pkg:a/_tokens.scss") < json.find("pkg:z/_tokens.scss"),
            "{json}"
        );
        Ok(())
    }

    #[test]
    fn lock_entry_defaults_old_json_to_t1_without_attestations() -> Result<(), serde_json::Error> {
        let digest = "blake3:0000000000000000000000000000000000000000000000000000000000000000";
        let lock_json = format!(
            r#"{{
                "lockfileVersion": "1",
                "entries": [{{
                    "canonicalUrl": "pkg:design-system/_tokens.scss",
                    "sifPath": "sif/design-system.sif.json",
                    "sifHash": "{digest}",
                    "interfaceHash": "{digest}",
                    "transitiveHash": "{digest}"
                }}]
            }}"#
        );

        let lock = read_omena_lock_json_v1(&lock_json)?;
        assert!(lock.omena_min_version.is_none());
        assert_eq!(lock.entries[0].trust_tier, OmenaSifTrustTierV1::T1);
        assert!(lock.entries[0].attestation_references.is_empty());
        assert!(lock.entries[0].attestation_verifications.is_empty());
        Ok(())
    }

    #[test]
    fn lock_frozen_verification_fails_when_min_version_exceeds_runtime()
    -> Result<(), serde_json::Error> {
        let sif = fixture_sif("pkg:design-system/_tokens.scss", b"$color: red !default;")?;
        let sif_json = write_omena_sif_json_v1(&sif)?;
        let lock = OmenaLockV1::new_with_min_version(
            vec![build_omena_lock_sif_entry_v1(
                "sif/design-system.sif.json",
                &sif,
            )?],
            Some("999.0.0".to_string()),
        );

        let report = verify_omena_lock_frozen_with_runtime_version_v1(&lock, "0.2.0", |_entry| {
            Ok(sif_json.clone())
        });

        assert!(!report.verified, "{report:?}");
        assert!(
            report
                .issues
                .iter()
                .any(|issue| issue.code == "omenaMinVersionUnsupported"),
            "{report:?}"
        );
        Ok(())
    }

    #[test]
    fn provenance_advisory_report_marks_reference_only_lock_as_advisory()
    -> Result<(), serde_json::Error> {
        let sif = fixture_sif("pkg:design-system/_tokens.scss", b"$color: red !default;")?;
        let mut entry = build_omena_lock_sif_entry_v1("sif/design-system.sif.json", &sif)?;
        entry.trust_tier = OmenaSifTrustTierV1::T3;
        entry
            .attestation_references
            .push(OmenaSifAttestationReferenceV1 {
                kind: "sigstore-bundle".to_string(),
                reference: "sif/design-system.sigstore.json".to_string(),
            });
        let lock = OmenaLockV1::new(vec![entry]);

        let report = summarize_omena_sif_provenance_advisory_v1(&lock);

        assert_eq!(report.enforcement, "referenceOnlyAdvisory");
        assert_eq!(report.network_access, "none");
        assert_eq!(report.entries[0].trust_tier, OmenaSifTrustTierV1::T3);
        assert_eq!(report.entries[0].attestation_reference_count, 1);
        assert_eq!(report.entries[0].attestation_verification_count, 0);
        assert_eq!(
            report.entries[0].advisory_message,
            "T2/T3 trust tiers require verified attestation evidence; references alone are advisory."
        );
        Ok(())
    }

    #[test]
    fn provenance_advisory_report_marks_verified_evidence_as_enforceable()
    -> Result<(), serde_json::Error> {
        let sif = fixture_sif("pkg:design-system/_tokens.scss", b"$color: red !default;")?;
        let mut entry = build_omena_lock_sif_entry_v1("sif/design-system.sif.json", &sif)?;
        entry.trust_tier = OmenaSifTrustTierV1::T2;
        let attestation_reference = "sif/design-system.sigstore.json".to_string();
        entry
            .attestation_references
            .push(OmenaSifAttestationReferenceV1 {
                kind: "sigstore-bundle".to_string(),
                reference: attestation_reference.clone(),
            });
        let attestation_statement =
            fixture_sif_artifact_provenance_statement_for_tier(&entry, OmenaSifTrustTierV1::T2);
        entry
            .attestation_verifications
            .push(OmenaSifAttestationVerificationV1 {
                kind: "omena-toolchain.sigstore".to_string(),
                reference: attestation_reference,
                verifier: "offline-sigstore-verifier".to_string(),
                verified_trust_tier: OmenaSifTrustTierV1::T2,
                verified_tlog_integrated_time: Some(1_717_000_000),
                sigstore_verification_policy: Some(OmenaSifSigstoreVerificationPolicyV1 {
                    trusted_root: "sigstore-production-trusted-root".to_string(),
                    transparency_log: true,
                    timestamp: true,
                    certificate_chain: true,
                    signed_certificate_timestamp: true,
                }),
                certificate_issuer: Some("https://token.actions.githubusercontent.com".to_string()),
                certificate_identity: Some(
                    "https://github.com/omenien/omena-css/.github/workflows/sif-keyless-attestation.yml@refs/heads/master"
                        .to_string(),
                ),
                attestation_statement: Some(attestation_statement),
            });
        let lock = OmenaLockV1::new(vec![entry]);

        let report = summarize_omena_sif_provenance_advisory_v1(&lock);

        assert_eq!(report.enforcement, "lockVerifyTier2Tier3WhenRequested");
        assert_eq!(
            report.entries[0].attestation_verification_policies[0].verified_tlog_integrated_time,
            Some(1_717_000_000)
        );
        assert_eq!(
            report.entries[0].attestation_verification_policies[0]
                .sigstore_verification_policy
                .as_ref()
                .map(|policy| policy.trusted_root.as_str()),
            Some("sigstore-production-trusted-root")
        );
        assert_eq!(report.entries[0].attestation_verification_count, 1);
        assert_eq!(report.entries[0].attestation_verification_policies.len(), 1);
        assert_eq!(
            report.entries[0].attestation_verification_policies[0]
                .certificate_issuer
                .as_deref(),
            Some("https://token.actions.githubusercontent.com")
        );
        assert_eq!(
            report.entries[0].attestation_verification_policies[0]
                .certificate_identity
                .as_deref(),
            Some(
                "https://github.com/omenien/omena-css/.github/workflows/sif-keyless-attestation.yml@refs/heads/master"
            )
        );
        assert_eq!(
            report.entries[0].attestation_verification_policies[0]
                .attestation_statement
                .as_ref()
                .and_then(|statement| statement.predicate_type.as_deref()),
            Some("https://slsa.dev/provenance/v1")
        );
        assert_eq!(
            report.entries[0].advisory_message,
            "Verified attestation evidence is recorded for this trust tier."
        );
        Ok(())
    }

    #[test]
    fn provenance_advisory_report_marks_invalid_evidence_as_non_enforceable()
    -> Result<(), serde_json::Error> {
        let sif = fixture_sif("pkg:design-system/_tokens.scss", b"$color: red !default;")?;
        let mut entry = build_omena_lock_sif_entry_v1("sif/design-system.sif.json", &sif)?;
        entry.trust_tier = OmenaSifTrustTierV1::T3;
        let attestation_reference = "sif/design-system.sigstore.json".to_string();
        entry
            .attestation_references
            .push(OmenaSifAttestationReferenceV1 {
                kind: "sigstore-bundle".to_string(),
                reference: attestation_reference.clone(),
            });
        entry
            .attestation_verifications
            .push(OmenaSifAttestationVerificationV1 {
                kind: "omena-toolchain.sigstore".to_string(),
                reference: attestation_reference,
                verifier: "sigstore-verify".to_string(),
                verified_trust_tier: OmenaSifTrustTierV1::T3,
                verified_tlog_integrated_time: Some(1_717_000_000),
                sigstore_verification_policy: Some(fixture_sigstore_verification_policy()),
                certificate_issuer: Some("https://github.com/login/oauth".to_string()),
                certificate_identity: None,
                attestation_statement: None,
            });
        let lock = OmenaLockV1::new(vec![entry]);

        let report = summarize_omena_sif_provenance_advisory_v1(&lock);

        assert_eq!(report.enforcement, "invalidRecordedAttestationEvidence");
        assert_eq!(report.entries[0].recorded_attestation_verification_count, 1);
        assert_eq!(report.entries[0].attestation_verification_count, 0);
        assert_eq!(report.entries[0].invalid_attestation_verification_count, 1);
        assert!(
            report.entries[0]
                .attestation_verification_policies
                .is_empty()
        );
        assert_eq!(
            report.entries[0].invalid_attestation_verification_issues[0].verified_trust_tier,
            OmenaSifTrustTierV1::T3
        );
        assert!(
            report.entries[0].invalid_attestation_verification_issues[0]
                .reason
                .contains("requires the Omena CI OIDC certificateIssuer")
        );
        assert_eq!(
            report.entries[0].advisory_message,
            "Recorded attestation evidence is invalid; run omena lock verify --tier t2|t3 for details."
        );
        Ok(())
    }

    #[test]
    fn npm_provenance_metadata_references_do_not_upgrade_without_verification()
    -> Result<(), serde_json::Error> {
        let metadata = json!({
            "name": "design-system",
            "version": "1.0.0",
            "dist": {
                "attestations": {
                    "provenance": [
                        "https://registry.npmjs.org/-/npm/v1/attestations/design-system@1.0.0/provenance",
                        {"url": "https://registry.npmjs.org/-/npm/v1/attestations/design-system@1.0.0/bundle"}
                    ]
                }
            }
        });
        let references = collect_omena_sif_npm_provenance_attestation_references_v1(
            &serde_json::to_string(&metadata)?,
        )?;
        assert_eq!(references.len(), 2, "{references:?}");

        let sif = fixture_sif("pkg:design-system/_tokens.scss", b"$color: red !default;")?;
        let mut entry = build_omena_lock_sif_entry_v1("sif/design-system.sif.json", &sif)?;
        let added =
            apply_omena_sif_npm_provenance_references_to_lock_entry_v1(&mut entry, &references);

        assert_eq!(added, 2);
        assert_eq!(entry.trust_tier, OmenaSifTrustTierV1::T1);
        assert_eq!(entry.attestation_references.len(), 2);
        assert!(entry.attestation_verifications.is_empty());
        Ok(())
    }

    #[test]
    fn only_omena_published_evidence_controls_elevated_trust_tiers() -> Result<(), serde_json::Error>
    {
        let sif = fixture_sif("pkg:design-system/_tokens.scss", b"$color: red !default;")?;
        let mut entry = build_omena_lock_sif_entry_v1("sif/design-system.sif.json", &sif)?;
        entry.trust_tier = OmenaSifTrustTierV1::T2;
        let attestation_reference =
            "https://registry.npmjs.org/-/npm/v1/attestations/design-system@1.0.0/provenance"
                .to_string();
        entry
            .attestation_references
            .push(OmenaSifAttestationReferenceV1 {
                kind: "npm-provenance.url".to_string(),
                reference: attestation_reference.clone(),
            });

        assert!(!omena_lock_entry_has_verified_attestation_for_tier_v1(
            &entry,
            OmenaSifTrustTierV1::T2
        ));

        entry
            .attestation_verifications
            .push(OmenaSifAttestationVerificationV1 {
                kind: "npm-provenance.sigstore".to_string(),
                reference: attestation_reference.clone(),
                verifier: "omena-sif-test-fixture".to_string(),
                verified_trust_tier: OmenaSifTrustTierV1::T2,
                verified_tlog_integrated_time: None,
                sigstore_verification_policy: None,
                certificate_issuer: None,
                certificate_identity: None,
                attestation_statement: None,
            });

        assert!(!omena_lock_entry_has_verified_attestation_for_tier_v1(
            &entry,
            OmenaSifTrustTierV1::T2
        ));
        entry.attestation_verifications[0].verified_tlog_integrated_time = Some(1_717_000_000);
        entry.attestation_verifications[0].sigstore_verification_policy =
            Some(fixture_sigstore_verification_policy());
        entry.attestation_verifications[0].certificate_issuer =
            Some("https://token.actions.githubusercontent.com".to_string());
        assert!(!omena_lock_entry_has_verified_attestation_for_tier_v1(
            &entry,
            OmenaSifTrustTierV1::T2
        ));
        entry.attestation_verifications[0].attestation_statement =
            Some(fixture_provenance_statement());
        assert!(!omena_lock_entry_has_verified_attestation_for_tier_v1(
            &entry,
            OmenaSifTrustTierV1::T2
        ));
        assert!(!omena_lock_entry_has_verified_attestation_for_tier_v1(
            &entry,
            OmenaSifTrustTierV1::T3
        ));

        let mut sigstore_entry = build_omena_lock_sif_entry_v1("sif/design-system.sif.json", &sif)?;
        sigstore_entry.trust_tier = OmenaSifTrustTierV1::T2;
        sigstore_entry
            .attestation_references
            .push(OmenaSifAttestationReferenceV1 {
                kind: "npm-provenance.url".to_string(),
                reference: attestation_reference.clone(),
            });
        sigstore_entry
            .attestation_verifications
            .push(OmenaSifAttestationVerificationV1 {
                kind: "npm-provenance.sigstore".to_string(),
                reference: attestation_reference.clone(),
                verifier: "sigstore-verify".to_string(),
                verified_trust_tier: OmenaSifTrustTierV1::T2,
                verified_tlog_integrated_time: Some(1_717_000_000),
                sigstore_verification_policy: None,
                certificate_issuer: Some("https://github.com/login/oauth".to_string()),
                certificate_identity: None,
                attestation_statement: None,
            });
        assert!(!omena_lock_entry_has_verified_attestation_for_tier_v1(
            &sigstore_entry,
            OmenaSifTrustTierV1::T2
        ));
        sigstore_entry.attestation_verifications[0].sigstore_verification_policy =
            Some(OmenaSifSigstoreVerificationPolicyV1 {
                trusted_root: "sigstore-production-trusted-root".to_string(),
                transparency_log: true,
                timestamp: true,
                certificate_chain: true,
                signed_certificate_timestamp: true,
            });
        sigstore_entry.attestation_verifications[0].certificate_issuer = None;
        assert!(!omena_lock_entry_has_verified_attestation_for_tier_v1(
            &sigstore_entry,
            OmenaSifTrustTierV1::T2
        ));
        sigstore_entry.attestation_verifications[0].certificate_issuer =
            Some("https://github.com/login/oauth".to_string());
        assert!(!omena_lock_entry_has_verified_attestation_for_tier_v1(
            &sigstore_entry,
            OmenaSifTrustTierV1::T2
        ));
        sigstore_entry.attestation_verifications[0].attestation_statement =
            Some(fixture_provenance_statement());
        assert!(!omena_lock_entry_has_verified_attestation_for_tier_v1(
            &sigstore_entry,
            OmenaSifTrustTierV1::T2
        ));

        entry.trust_tier = OmenaSifTrustTierV1::T3;
        entry
            .attestation_verifications
            .push(OmenaSifAttestationVerificationV1 {
                kind: "omena-toolchain.sigstore".to_string(),
                reference: attestation_reference,
                verifier: "omena-sif-test-fixture".to_string(),
                verified_trust_tier: OmenaSifTrustTierV1::T3,
                verified_tlog_integrated_time: None,
                sigstore_verification_policy: None,
                certificate_issuer: Some("https://github.com/login/oauth".to_string()),
                certificate_identity: None,
                attestation_statement: None,
            });
        assert!(!omena_lock_entry_has_verified_attestation_for_tier_v1(
            &entry,
            OmenaSifTrustTierV1::T3
        ));

        let mut toolchain_entry =
            build_omena_lock_sif_entry_v1("sif/design-system.sif.json", &sif)?;
        toolchain_entry.trust_tier = OmenaSifTrustTierV1::T3;
        toolchain_entry
            .attestation_references
            .push(OmenaSifAttestationReferenceV1 {
                kind: "sigstore-bundle".to_string(),
                reference: "sif/design-system.sigstore.json".to_string(),
            });
        toolchain_entry
            .attestation_verifications
            .push(OmenaSifAttestationVerificationV1 {
                kind: "omena-toolchain.sigstore".to_string(),
                reference: "sif/design-system.sigstore.json".to_string(),
                verifier: "omena-sif-test-fixture".to_string(),
                verified_trust_tier: OmenaSifTrustTierV1::T3,
                verified_tlog_integrated_time: Some(1_717_000_000),
                sigstore_verification_policy: Some(fixture_sigstore_verification_policy()),
                certificate_issuer: Some("https://github.com/login/oauth".to_string()),
                certificate_identity: Some("https://github.com/omenien/omena-css/.github/workflows/sif-keyless-attestation.yml@refs/heads/master".to_string()),
                attestation_statement: Some(fixture_sif_artifact_provenance_statement(&toolchain_entry)),
            });
        assert!(!omena_lock_entry_has_verified_attestation_for_tier_v1(
            &toolchain_entry,
            OmenaSifTrustTierV1::T3
        ));
        toolchain_entry.attestation_verifications[0].certificate_issuer =
            Some(OMENA_SIF_PUBLISHED_ATTESTATION_CERTIFICATE_ISSUER_V1.to_string());
        assert!(omena_lock_entry_has_verified_attestation_for_tier_v1(
            &toolchain_entry,
            OmenaSifTrustTierV1::T3
        ));
        Ok(())
    }

    #[test]
    fn omena_published_attestation_report_upgrades_matching_lock_entry() -> Result<(), String> {
        let sif = fixture_sif("pkg:design-system/_tokens.scss", b"$color: red !default;")
            .map_err(|error| error.to_string())?;
        let mut entry = build_omena_lock_sif_entry_v1("sif/design-system.sif.json", &sif)
            .map_err(|error| error.to_string())?;
        let provenance_reference = "sif/design-system.sigstore.json";
        entry
            .attestation_references
            .push(OmenaSifAttestationReferenceV1 {
                kind: "sigstore-bundle".to_string(),
                reference: provenance_reference.to_string(),
            });
        let expected_verified = true;
        let report = OmenaSifAttestationVerificationReportV1 {
            schema_version: "1".to_string(),
            product: "omena-sif.attestation-verification-report".to_string(),
            verified: expected_verified,
            kind: "omena-toolchain.sigstore".to_string(),
            reference: provenance_reference.to_string(),
            verifier: "offline-sigstore-verifier".to_string(),
            verified_trust_tier: OmenaSifTrustTierV1::T2,
            verified_tlog_integrated_time: Some(1_717_000_000),
            sigstore_verification_policy: Some(fixture_sigstore_verification_policy()),
            certificate_issuer: Some("https://token.actions.githubusercontent.com".to_string()),
            certificate_identity: Some("https://github.com/omenien/omena-css/.github/workflows/sif-keyless-attestation.yml@refs/heads/master".to_string()),
            attestation_statement: Some(fixture_sif_artifact_provenance_statement_for_tier(
                &entry,
                OmenaSifTrustTierV1::T2,
            )),
            subject_canonical_url: entry.canonical_url.clone(),
            subject_sif_hash: entry.sif_hash.clone(),
        };

        let applied =
            apply_omena_sif_attestation_verification_report_to_lock_entry_v1(&mut entry, &report)?;

        assert!(applied);
        assert_eq!(entry.trust_tier, OmenaSifTrustTierV1::T2);
        assert_eq!(entry.attestation_verifications.len(), 1);
        assert_eq!(
            entry.attestation_verifications[0]
                .certificate_issuer
                .as_deref(),
            Some("https://token.actions.githubusercontent.com")
        );
        assert_eq!(
            entry.attestation_verifications[0]
                .certificate_identity
                .as_deref(),
            Some(
                "https://github.com/omenien/omena-css/.github/workflows/sif-keyless-attestation.yml@refs/heads/master"
            )
        );
        assert!(omena_lock_entry_has_verified_attestation_for_tier_v1(
            &entry,
            OmenaSifTrustTierV1::T2
        ));
        Ok(())
    }

    #[test]
    fn verified_attestation_report_rejects_unrecorded_reference() -> Result<(), String> {
        let sif = fixture_sif("pkg:design-system/_tokens.scss", b"$color: red !default;")
            .map_err(|error| error.to_string())?;
        let mut entry = build_omena_lock_sif_entry_v1("sif/design-system.sif.json", &sif)
            .map_err(|error| error.to_string())?;
        let expected_verified = true;
        let report = OmenaSifAttestationVerificationReportV1 {
            schema_version: "1".to_string(),
            product: "omena-sif.attestation-verification-report".to_string(),
            verified: expected_verified,
            kind: "omena-toolchain.sigstore".to_string(),
            reference: "sif/unrecorded.sigstore.json".to_string(),
            verifier: "offline-sigstore-verifier".to_string(),
            verified_trust_tier: OmenaSifTrustTierV1::T2,
            verified_tlog_integrated_time: Some(1_717_000_000),
            sigstore_verification_policy: Some(fixture_sigstore_verification_policy()),
            certificate_issuer: Some("https://token.actions.githubusercontent.com".to_string()),
            certificate_identity: Some("https://github.com/omenien/omena-css/.github/workflows/sif-keyless-attestation.yml@refs/heads/master".to_string()),
            attestation_statement: Some(fixture_sif_artifact_provenance_statement_for_tier(
                &entry,
                OmenaSifTrustTierV1::T2,
            )),
            subject_canonical_url: entry.canonical_url.clone(),
            subject_sif_hash: entry.sif_hash.clone(),
        };

        let result =
            apply_omena_sif_attestation_verification_report_to_lock_entry_v1(&mut entry, &report);

        assert!(
            matches!(result.as_ref(), Err(message) if message.contains("was not recorded")),
            "{result:?}"
        );
        assert!(entry.attestation_verifications.is_empty());
        Ok(())
    }

    #[test]
    fn elevated_attestation_report_requires_omena_toolchain_kind() -> Result<(), String> {
        let sif = fixture_sif("pkg:design-system/_tokens.scss", b"$color: red !default;")
            .map_err(|error| error.to_string())?;
        let mut entry = build_omena_lock_sif_entry_v1("sif/design-system.sif.json", &sif)
            .map_err(|error| error.to_string())?;
        let provenance_reference =
            "https://registry.npmjs.org/-/npm/v1/attestations/design-system@1.0.0/provenance";
        entry
            .attestation_references
            .push(OmenaSifAttestationReferenceV1 {
                kind: "npm-provenance.url".to_string(),
                reference: provenance_reference.to_string(),
            });
        let report = read_omena_sif_attestation_verification_report_json_v1(
            &json!({
                "schemaVersion": "1",
                "product": "omena-sif.attestation-verification-report",
                "verified": true,
                "kind": "npm-provenance.sigstore",
                "reference": provenance_reference,
                "verifier": "offline-sigstore-verifier",
                "verifiedTrustTier": "t3",
                "subjectCanonicalUrl": entry.canonical_url.as_str(),
                "subjectSifHash": entry.sif_hash.as_str()
            })
            .to_string(),
        )
        .map_err(|error| error.to_string())?;

        let result =
            apply_omena_sif_attestation_verification_report_to_lock_entry_v1(&mut entry, &report);

        assert!(
            matches!(
                result.as_ref(),
                Err(message) if message.contains("elevated SIF provenance requires kind omena-toolchain.*")
            ),
            "{result:?}"
        );
        assert!(entry.attestation_verifications.is_empty());
        assert_eq!(entry.trust_tier, OmenaSifTrustTierV1::T1);
        Ok(())
    }

    #[test]
    fn elevated_attestation_report_requires_certificate_identity() -> Result<(), String> {
        let sif = fixture_sif("pkg:design-system/_tokens.scss", b"$color: red !default;")
            .map_err(|error| error.to_string())?;
        let mut entry = build_omena_lock_sif_entry_v1("sif/design-system.sif.json", &sif)
            .map_err(|error| error.to_string())?;
        let provenance_reference = "sif/design-system.sigstore.json";
        entry
            .attestation_references
            .push(OmenaSifAttestationReferenceV1 {
                kind: "sigstore-bundle".to_string(),
                reference: provenance_reference.to_string(),
            });
        let report = read_omena_sif_attestation_verification_report_json_v1(
            &json!({
                "schemaVersion": "1",
                "product": "omena-sif.attestation-verification-report",
                "verified": true,
                "kind": "omena-toolchain.sigstore",
                "reference": provenance_reference,
                "verifier": "offline-sigstore-verifier",
                "verifiedTrustTier": "t3",
                "certificateIssuer": OMENA_SIF_PUBLISHED_ATTESTATION_CERTIFICATE_ISSUER_V1,
                "subjectCanonicalUrl": entry.canonical_url.as_str(),
                "subjectSifHash": entry.sif_hash.as_str()
            })
            .to_string(),
        )
        .map_err(|error| error.to_string())?;

        let result =
            apply_omena_sif_attestation_verification_report_to_lock_entry_v1(&mut entry, &report);

        assert!(
            matches!(
                result.as_ref(),
                Err(message) if message.contains("requires the Omena keyless workflow certificateIdentity")
            ),
            "{result:?}"
        );
        assert!(entry.attestation_verifications.is_empty());
        assert_eq!(entry.trust_tier, OmenaSifTrustTierV1::T1);
        Ok(())
    }

    #[test]
    fn verified_attestation_report_rejects_incompatible_reference_kind() -> Result<(), String> {
        let sif = fixture_sif("pkg:design-system/_tokens.scss", b"$color: red !default;")
            .map_err(|error| error.to_string())?;
        let mut entry = build_omena_lock_sif_entry_v1("sif/design-system.sif.json", &sif)
            .map_err(|error| error.to_string())?;
        let provenance_reference =
            "https://registry.npmjs.org/-/npm/v1/attestations/design-system@1.0.0/provenance";
        entry
            .attestation_references
            .push(OmenaSifAttestationReferenceV1 {
                kind: "npm-provenance.url".to_string(),
                reference: provenance_reference.to_string(),
            });
        let report = read_omena_sif_attestation_verification_report_json_v1(
            &json!({
                "schemaVersion": "1",
                "product": "omena-sif.attestation-verification-report",
                "verified": true,
                "kind": "omena-toolchain.sigstore",
                "reference": provenance_reference,
                "verifier": "offline-sigstore-verifier",
                "verifiedTrustTier": "t3",
                "verifiedTlogIntegratedTime": 1717000000,
                "sigstoreVerificationPolicy": fixture_sigstore_verification_policy_json(),
                "certificateIssuer": OMENA_SIF_PUBLISHED_ATTESTATION_CERTIFICATE_ISSUER_V1,
                "certificateIdentity": OMENA_SIF_PUBLISHED_ATTESTATION_CERTIFICATE_IDENTITY_V1,
                "attestationStatement": fixture_provenance_statement_json(),
                "subjectCanonicalUrl": entry.canonical_url.as_str(),
                "subjectSifHash": entry.sif_hash.as_str()
            })
            .to_string(),
        )
        .map_err(|error| error.to_string())?;

        let result =
            apply_omena_sif_attestation_verification_report_to_lock_entry_v1(&mut entry, &report);

        assert!(
            matches!(
                result.as_ref(),
                Err(message) if message.contains("compatible kind")
            ),
            "{result:?}"
        );
        assert!(entry.attestation_verifications.is_empty());
        assert_eq!(entry.trust_tier, OmenaSifTrustTierV1::T1);
        Ok(())
    }

    #[test]
    fn verified_attestation_report_t3_requires_sif_statement_subject() -> Result<(), String> {
        let sif = fixture_sif("pkg:design-system/_tokens.scss", b"$color: red !default;")
            .map_err(|error| error.to_string())?;
        let mut entry = build_omena_lock_sif_entry_v1("sif/design-system.sif.json", &sif)
            .map_err(|error| error.to_string())?;
        let provenance_reference = "sif/design-system.sigstore.json";
        entry
            .attestation_references
            .push(OmenaSifAttestationReferenceV1 {
                kind: "sigstore-bundle".to_string(),
                reference: provenance_reference.to_string(),
            });
        let verified = true;
        let mut report = OmenaSifAttestationVerificationReportV1 {
            schema_version: "1".to_string(),
            product: "omena-sif.attestation-verification-report".to_string(),
            verified,
            kind: "omena-toolchain.sigstore".to_string(),
            reference: provenance_reference.to_string(),
            verifier: "offline-sigstore-verifier".to_string(),
            verified_trust_tier: OmenaSifTrustTierV1::T3,
            verified_tlog_integrated_time: Some(1_717_000_000),
            sigstore_verification_policy: Some(fixture_sigstore_verification_policy()),
            certificate_issuer: Some(
                OMENA_SIF_PUBLISHED_ATTESTATION_CERTIFICATE_ISSUER_V1.to_string(),
            ),
            certificate_identity: Some(
                OMENA_SIF_PUBLISHED_ATTESTATION_CERTIFICATE_IDENTITY_V1.to_string(),
            ),
            attestation_statement: Some(fixture_provenance_statement()),
            subject_canonical_url: entry.canonical_url.clone(),
            subject_sif_hash: entry.sif_hash.clone(),
        };

        let unbound_subject =
            apply_omena_sif_attestation_verification_report_to_lock_entry_v1(&mut entry, &report);
        assert!(
            matches!(
                unbound_subject.as_ref(),
                Err(message) if message.contains("must bind the canonical published subject")
            ),
            "{unbound_subject:?}"
        );
        assert!(entry.attestation_verifications.is_empty());
        assert_eq!(entry.trust_tier, OmenaSifTrustTierV1::T1);

        let mut name_only_statement = fixture_sif_artifact_provenance_statement(&entry);
        name_only_statement.subject_digests = vec![OmenaSifAttestationSubjectDigestV1 {
            name: "sif/other.sif.json".to_string(),
            algorithm: "sha256".to_string(),
            digest: "abcdef0123456789".to_string(),
        }];
        report.attestation_statement = Some(name_only_statement);
        let name_only_subject =
            apply_omena_sif_attestation_verification_report_to_lock_entry_v1(&mut entry, &report);
        assert!(
            matches!(
                name_only_subject.as_ref(),
                Err(message) if message.contains("subjectNames and subjectDigests")
            ),
            "{name_only_subject:?}"
        );
        assert!(entry.attestation_verifications.is_empty());

        let mut digest_only_statement = fixture_sif_artifact_provenance_statement(&entry);
        digest_only_statement.subject_names = vec!["sif/other.sif.json".to_string()];
        report.attestation_statement = Some(digest_only_statement);
        let digest_only_subject =
            apply_omena_sif_attestation_verification_report_to_lock_entry_v1(&mut entry, &report);
        assert!(
            matches!(
                digest_only_subject.as_ref(),
                Err(message) if message.contains("subjectNames and subjectDigests")
            ),
            "{digest_only_subject:?}"
        );
        assert!(entry.attestation_verifications.is_empty());

        let mut wrong_digest_algorithm_statement =
            fixture_sif_artifact_provenance_statement(&entry);
        wrong_digest_algorithm_statement.subject_digests =
            vec![OmenaSifAttestationSubjectDigestV1 {
                name: entry.sif_path.clone(),
                algorithm: "blake3".to_string(),
                digest: "abcdef0123456789".to_string(),
            }];
        report.attestation_statement = Some(wrong_digest_algorithm_statement);
        let wrong_digest_algorithm_subject =
            apply_omena_sif_attestation_verification_report_to_lock_entry_v1(&mut entry, &report);
        assert!(
            matches!(
                wrong_digest_algorithm_subject.as_ref(),
                Err(message) if message.contains("subjectNames and subjectDigests")
            ),
            "{wrong_digest_algorithm_subject:?}"
        );
        assert!(entry.attestation_verifications.is_empty());

        report.attestation_statement = Some(fixture_sif_artifact_provenance_statement(&entry));
        let applied =
            apply_omena_sif_attestation_verification_report_to_lock_entry_v1(&mut entry, &report)?;

        assert!(applied);
        assert_eq!(entry.trust_tier, OmenaSifTrustTierV1::T3);
        assert!(omena_lock_entry_has_verified_attestation_for_tier_v1(
            &entry,
            OmenaSifTrustTierV1::T3
        ));
        Ok(())
    }

    #[test]
    fn verified_attestation_report_rejects_unverified_or_mismatched_subject() -> Result<(), String>
    {
        let sif = fixture_sif("pkg:design-system/_tokens.scss", b"$color: red !default;")
            .map_err(|error| error.to_string())?;
        let mut entry = build_omena_lock_sif_entry_v1("sif/design-system.sif.json", &sif)
            .map_err(|error| error.to_string())?;
        let attestation_reference = "sif/design-system.sigstore.json";
        entry
            .attestation_references
            .push(OmenaSifAttestationReferenceV1 {
                kind: "sigstore-bundle".to_string(),
                reference: attestation_reference.to_string(),
            });
        let changed_sif = fixture_sif("pkg:design-system/_tokens.scss", b"$color: blue !default;")
            .map_err(|error| error.to_string())?;
        let changed_entry =
            build_omena_lock_sif_entry_v1("sif/design-system.changed.sif.json", &changed_sif)
                .map_err(|error| error.to_string())?;
        let verified = true;
        let mut report = OmenaSifAttestationVerificationReportV1 {
            schema_version: "1".to_string(),
            product: "omena-sif.attestation-verification-report".to_string(),
            verified,
            kind: "omena-toolchain.sigstore".to_string(),
            reference: attestation_reference.to_string(),
            verifier: "offline-sigstore-verifier".to_string(),
            verified_trust_tier: OmenaSifTrustTierV1::T2,
            verified_tlog_integrated_time: Some(1_717_000_000),
            sigstore_verification_policy: Some(fixture_sigstore_verification_policy()),
            certificate_issuer: Some("https://token.actions.githubusercontent.com".to_string()),
            certificate_identity: Some("https://github.com/omenien/omena-css/.github/workflows/sif-keyless-attestation.yml@refs/heads/master".to_string()),
            attestation_statement: Some(
                fixture_sif_artifact_provenance_statement_for_tier(
                    &entry,
                    OmenaSifTrustTierV1::T2,
                ),
            ),
            subject_canonical_url: entry.canonical_url.clone(),
            subject_sif_hash: changed_entry.sif_hash,
        };

        let hash_mismatch =
            apply_omena_sif_attestation_verification_report_to_lock_entry_v1(&mut entry, &report);
        assert!(hash_mismatch.is_err(), "{hash_mismatch:?}");

        report.subject_canonical_url = "pkg:other/_tokens.scss".to_string();
        let unmatched =
            apply_omena_sif_attestation_verification_report_to_lock_entry_v1(&mut entry, &report)?;
        assert!(!unmatched);

        report.subject_canonical_url = entry.canonical_url.clone();
        report.subject_sif_hash = entry.sif_hash.clone();
        report.verified = false;
        let unverified =
            apply_omena_sif_attestation_verification_report_to_lock_entry_v1(&mut entry, &report);
        assert!(unverified.is_err(), "{unverified:?}");
        Ok(())
    }

    #[test]
    fn verified_attestation_report_rejects_wrong_contract_or_empty_evidence() -> Result<(), String>
    {
        let sif = fixture_sif("pkg:design-system/_tokens.scss", b"$color: red !default;")
            .map_err(|error| error.to_string())?;
        let mut entry = build_omena_lock_sif_entry_v1("sif/design-system.sif.json", &sif)
            .map_err(|error| error.to_string())?;
        let attestation_reference = "sif/design-system.sigstore.json";
        entry
            .attestation_references
            .push(OmenaSifAttestationReferenceV1 {
                kind: "sigstore-bundle".to_string(),
                reference: attestation_reference.to_string(),
            });
        let verified = true;
        let mut report = OmenaSifAttestationVerificationReportV1 {
            schema_version: "0".to_string(),
            product: "omena-sif.attestation-verification-report".to_string(),
            verified,
            kind: "omena-toolchain.sigstore".to_string(),
            reference: attestation_reference.to_string(),
            verifier: "offline-sigstore-verifier".to_string(),
            verified_trust_tier: OmenaSifTrustTierV1::T2,
            verified_tlog_integrated_time: None,
            sigstore_verification_policy: None,
            certificate_issuer: Some("https://token.actions.githubusercontent.com".to_string()),
            certificate_identity: Some(
                OMENA_SIF_PUBLISHED_ATTESTATION_CERTIFICATE_IDENTITY_V1.to_string(),
            ),
            attestation_statement: Some(fixture_provenance_statement()),
            subject_canonical_url: entry.canonical_url.clone(),
            subject_sif_hash: entry.sif_hash.clone(),
        };

        let bad_schema =
            apply_omena_sif_attestation_verification_report_to_lock_entry_v1(&mut entry, &report);
        assert!(bad_schema.is_err(), "{bad_schema:?}");

        report.schema_version = "1".to_string();
        report.product = "other-product".to_string();
        let bad_product =
            apply_omena_sif_attestation_verification_report_to_lock_entry_v1(&mut entry, &report);
        assert!(bad_product.is_err(), "{bad_product:?}");

        report.product = "omena-sif.attestation-verification-report".to_string();
        report.verifier.clear();
        let empty_verifier =
            apply_omena_sif_attestation_verification_report_to_lock_entry_v1(&mut entry, &report);
        assert!(empty_verifier.is_err(), "{empty_verifier:?}");

        report.verifier = "offline-sigstore-verifier".to_string();
        report.verified_tlog_integrated_time = Some(0);
        let bad_integrated_time =
            apply_omena_sif_attestation_verification_report_to_lock_entry_v1(&mut entry, &report);
        assert!(bad_integrated_time.is_err(), "{bad_integrated_time:?}");

        report.verified_tlog_integrated_time = None;
        report.sigstore_verification_policy = Some(OmenaSifSigstoreVerificationPolicyV1 {
            trusted_root: "sigstore-production-trusted-root".to_string(),
            transparency_log: false,
            timestamp: true,
            certificate_chain: true,
            signed_certificate_timestamp: true,
        });
        let weak_sigstore_policy =
            apply_omena_sif_attestation_verification_report_to_lock_entry_v1(&mut entry, &report);
        assert!(weak_sigstore_policy.is_err(), "{weak_sigstore_policy:?}");

        report.sigstore_verification_policy = None;
        report.certificate_issuer = Some(" ".to_string());
        let empty_issuer =
            apply_omena_sif_attestation_verification_report_to_lock_entry_v1(&mut entry, &report);
        assert!(empty_issuer.is_err(), "{empty_issuer:?}");

        report.certificate_issuer = None;
        report.verifier = "sigstore-verify".to_string();
        report.sigstore_verification_policy = Some(OmenaSifSigstoreVerificationPolicyV1 {
            trusted_root: "sigstore-production-trusted-root".to_string(),
            transparency_log: true,
            timestamp: true,
            certificate_chain: true,
            signed_certificate_timestamp: true,
        });
        report.verified_tlog_integrated_time = Some(1_717_000_000);
        let sigstore_without_issuer =
            apply_omena_sif_attestation_verification_report_to_lock_entry_v1(&mut entry, &report);
        assert!(
            matches!(
                sigstore_without_issuer.as_ref(),
                Err(message) if message.contains("requires the Omena CI OIDC certificateIssuer")
            ),
            "{sigstore_without_issuer:?}"
        );
        report.certificate_issuer = Some("https://token.actions.githubusercontent.com".to_string());
        report.verified_tlog_integrated_time = None;
        let sigstore_without_log_time =
            apply_omena_sif_attestation_verification_report_to_lock_entry_v1(&mut entry, &report);
        assert!(
            matches!(
                sigstore_without_log_time.as_ref(),
                Err(message) if message.contains("requires verifiedTlogIntegratedTime")
            ),
            "{sigstore_without_log_time:?}"
        );
        report.verified_tlog_integrated_time = Some(1_717_000_000);
        report.attestation_statement = None;
        let provenance_without_statement =
            apply_omena_sif_attestation_verification_report_to_lock_entry_v1(&mut entry, &report);
        assert!(
            matches!(
                provenance_without_statement.as_ref(),
                Err(message) if message.contains("requires attestationStatement")
            ),
            "{provenance_without_statement:?}"
        );
        report.attestation_statement = Some(fixture_provenance_statement());
        let statement = report
            .attestation_statement
            .as_mut()
            .ok_or_else(|| "fixture statement should be present".to_string())?;
        statement.source_commit = None;
        let provenance_without_source_commit =
            apply_omena_sif_attestation_verification_report_to_lock_entry_v1(&mut entry, &report);
        assert!(
            matches!(
                provenance_without_source_commit.as_ref(),
                Err(message) if message.contains("requires sourceCommit")
            ),
            "{provenance_without_source_commit:?}"
        );
        Ok(())
    }

    #[test]
    fn lock_frozen_verification_passes_for_matching_sifs() -> Result<(), serde_json::Error> {
        let sif = fixture_sif("pkg:design-system/_tokens.scss", b"$color: red !default;")?;
        let sif_json = write_omena_sif_json_v1(&sif)?;
        let reference = "sif/design-system.sigstore.json".to_string();
        let mut entry = build_omena_lock_sif_entry_v1("sif/design-system.sif.json", &sif)?;
        entry.trust_tier = OmenaSifTrustTierV1::T3;
        entry
            .attestation_references
            .push(OmenaSifAttestationReferenceV1 {
                kind: "sigstore-bundle".to_string(),
                reference: reference.clone(),
            });
        let statement = fixture_sif_artifact_provenance_statement(&entry);
        entry
            .attestation_verifications
            .push(OmenaSifAttestationVerificationV1 {
                kind: "omena-toolchain.sigstore".to_string(),
                reference,
                verifier: "sigstore-verify".to_string(),
                verified_trust_tier: OmenaSifTrustTierV1::T3,
                verified_tlog_integrated_time: Some(1_717_000_000),
                sigstore_verification_policy: Some(fixture_sigstore_verification_policy()),
                certificate_issuer: Some(
                    OMENA_SIF_PUBLISHED_ATTESTATION_CERTIFICATE_ISSUER_V1.to_string(),
                ),
                certificate_identity: Some(
                    OMENA_SIF_PUBLISHED_ATTESTATION_CERTIFICATE_IDENTITY_V1.to_string(),
                ),
                attestation_statement: Some(statement),
            });
        let lock = OmenaLockV1::new(vec![entry]);
        let mut files = BTreeMap::new();
        files.insert("sif/design-system.sif.json".to_string(), sif_json);

        let report = verify_omena_lock_frozen_v1(&lock, |entry| {
            files
                .get(&entry.sif_path)
                .cloned()
                .ok_or_else(|| format!("missing {}", entry.sif_path))
        });

        assert!(report.verified, "{report:?}");
        assert_eq!(report.entries_checked, 1);
        assert!(report.issues.is_empty());
        Ok(())
    }

    #[test]
    fn lock_frozen_verification_fails_for_invalid_recorded_attestation()
    -> Result<(), serde_json::Error> {
        let sif = fixture_sif("pkg:design-system/_tokens.scss", b"$color: red !default;")?;
        let sif_json = write_omena_sif_json_v1(&sif)?;
        let mut entry = build_omena_lock_sif_entry_v1("sif/design-system.sif.json", &sif)?;
        entry.trust_tier = OmenaSifTrustTierV1::T3;
        entry
            .attestation_references
            .push(OmenaSifAttestationReferenceV1 {
                kind: "sigstore-bundle".to_string(),
                reference: "sif/design-system.sigstore.json".to_string(),
            });
        let mut statement = fixture_sif_artifact_provenance_statement(&entry);
        statement.subject_digests = vec![OmenaSifAttestationSubjectDigestV1 {
            name: entry.sif_path.clone(),
            algorithm: "sha256".to_string(),
            digest: "abcdef0123456789".to_string(),
        }];
        entry
            .attestation_verifications
            .push(OmenaSifAttestationVerificationV1 {
                kind: "omena-toolchain.sigstore".to_string(),
                reference: "sif/design-system.sigstore.json".to_string(),
                verifier: "sigstore-verify".to_string(),
                verified_trust_tier: OmenaSifTrustTierV1::T3,
                verified_tlog_integrated_time: Some(1_717_000_000),
                sigstore_verification_policy: Some(fixture_sigstore_verification_policy()),
                certificate_issuer: Some("https://github.com/login/oauth".to_string()),
                certificate_identity: Some("https://github.com/omenien/omena-css/.github/workflows/sif-keyless-attestation.yml@refs/heads/master".to_string()),
                attestation_statement: Some(statement),
            });
        let lock = OmenaLockV1::new(vec![entry]);
        let report = verify_omena_lock_frozen_v1(&lock, |_entry| Ok(sif_json.clone()));

        assert!(!report.verified, "{report:?}");
        assert!(
            report
                .issues
                .iter()
                .any(|issue| issue.code == "attestationVerificationInvalid"),
            "{report:?}"
        );
        Ok(())
    }

    #[test]
    fn lock_frozen_verification_fails_for_changed_sif() -> Result<(), serde_json::Error> {
        let locked_sif = fixture_sif("pkg:design-system/_tokens.scss", b"$color: red !default;")?;
        let changed_sif = fixture_sif("pkg:design-system/_tokens.scss", b"$color: blue !default;")?;
        let changed_json = write_omena_sif_json_v1(&changed_sif)?;
        let lock = OmenaLockV1::new(vec![build_omena_lock_sif_entry_v1(
            "sif/design-system.sif.json",
            &locked_sif,
        )?]);

        let report = verify_omena_lock_frozen_v1(&lock, |_entry| Ok(changed_json.clone()));

        assert!(!report.verified, "{report:?}");
        assert!(
            report
                .issues
                .iter()
                .any(|issue| issue.code == "sifHashMismatch"),
            "{report:?}"
        );
        Ok(())
    }

    fn fixture_generator() -> OmenaSifGeneratorV1 {
        OmenaSifGeneratorV1 {
            name: "omena-sifgen".to_string(),
            version: "0.1.0".to_string(),
            toolchain_id: "omena-sifgen@0.1".to_string(),
        }
    }

    fn fixture_source() -> OmenaSifSourceV1 {
        OmenaSifSourceV1 {
            syntax: OmenaSifSourceSyntaxV1::Scss,
        }
    }

    fn fixture_sigstore_verification_policy() -> OmenaSifSigstoreVerificationPolicyV1 {
        OmenaSifSigstoreVerificationPolicyV1 {
            trusted_root: "sigstore-production-trusted-root".to_string(),
            transparency_log: true,
            timestamp: true,
            certificate_chain: true,
            signed_certificate_timestamp: true,
        }
    }

    fn fixture_sigstore_verification_policy_json() -> Value {
        json!({
            "trustedRoot": "sigstore-production-trusted-root",
            "transparencyLog": true,
            "timestamp": true,
            "certificateChain": true,
            "signedCertificateTimestamp": true
        })
    }

    fn fixture_provenance_statement() -> OmenaSifAttestationStatementV1 {
        OmenaSifAttestationStatementV1 {
            statement_type: Some(IN_TOTO_STATEMENT_TYPE_V1.to_string()),
            predicate_type: Some(SLSA_PROVENANCE_PREDICATE_TYPE_V1.to_string()),
            source_repository: Some("https://github.com/omenien/omena-css".to_string()),
            source_ref: Some("refs/tags/v1.0.0".to_string()),
            source_commit: Some("0123456789abcdef".to_string()),
            builder_id: Some("https://github.com/actions/runner/github-hosted".to_string()),
            build_type: Some(
                "https://slsa-framework.github.io/github-actions-buildtypes/workflow/v1"
                    .to_string(),
            ),
            subject_names: vec!["pkg:npm/@omenacss/omena-css@1.0.0".to_string()],
            subject_digests: vec![OmenaSifAttestationSubjectDigestV1 {
                name: "pkg:npm/@omenacss/omena-css@1.0.0".to_string(),
                algorithm: "sha256".to_string(),
                digest: "0123456789abcdef".to_string(),
            }],
        }
    }

    fn fixture_sif_artifact_provenance_statement(
        entry: &OmenaLockSifEntryV1,
    ) -> OmenaSifAttestationStatementV1 {
        fixture_sif_artifact_provenance_statement_for_tier(entry, OmenaSifTrustTierV1::T3)
    }

    fn fixture_sif_artifact_provenance_statement_for_tier(
        entry: &OmenaLockSifEntryV1,
        trust_tier: OmenaSifTrustTierV1,
    ) -> OmenaSifAttestationStatementV1 {
        let subject_name = "fixture.attestation-subject.json".to_string();
        let subject = OmenaSifPublishedAttestationSubjectV1 {
            schema_version: OMENA_SIF_PUBLISHED_ATTESTATION_SUBJECT_SCHEMA_VERSION_V1.to_string(),
            product: OMENA_SIF_PUBLISHED_ATTESTATION_SUBJECT_PRODUCT_V1.to_string(),
            canonical_url: entry.canonical_url.clone(),
            trust_tier,
            sif_hash: entry.sif_hash.clone(),
        };
        let subject_json =
            write_omena_sif_published_attestation_subject_json_v1(&subject).unwrap_or_default();
        let subject_sha256 = Sha256::digest(subject_json.as_bytes())
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        OmenaSifAttestationStatementV1 {
            statement_type: Some(IN_TOTO_STATEMENT_TYPE_V1.to_string()),
            predicate_type: Some(SLSA_PROVENANCE_PREDICATE_TYPE_V1.to_string()),
            source_repository: Some("https://github.com/omenien/omena-css".to_string()),
            source_ref: Some("refs/tags/v1.0.0".to_string()),
            source_commit: Some("0123456789abcdef".to_string()),
            builder_id: Some("https://github.com/actions/runner/github-hosted".to_string()),
            build_type: Some(
                "https://slsa-framework.github.io/github-actions-buildtypes/workflow/v1"
                    .to_string(),
            ),
            subject_names: vec![subject_name.clone()],
            subject_digests: vec![OmenaSifAttestationSubjectDigestV1 {
                name: subject_name,
                algorithm: "sha256".to_string(),
                digest: subject_sha256,
            }],
        }
    }

    fn fixture_provenance_statement_json() -> Value {
        json!({
            "statementType": IN_TOTO_STATEMENT_TYPE_V1,
            "predicateType": SLSA_PROVENANCE_PREDICATE_TYPE_V1,
            "sourceRepository": "https://github.com/omenien/omena-css",
            "sourceRef": "refs/tags/v1.0.0",
            "sourceCommit": "0123456789abcdef",
            "builderId": "https://github.com/actions/runner/github-hosted",
            "buildType": "https://slsa-framework.github.io/github-actions-buildtypes/workflow/v1",
            "subjectNames": ["pkg:npm/@omenacss/omena-css@1.0.0"],
            "subjectDigests": [
                {
                    "name": "pkg:npm/@omenacss/omena-css@1.0.0",
                    "algorithm": "sha256",
                    "digest": "0123456789abcdef"
                }
            ]
        })
    }

    fn fixture_sif(
        canonical_url: &str,
        source_bytes: &[u8],
    ) -> Result<OmenaSifV1, serde_json::Error> {
        OmenaSifV1::from_static_exports(
            canonical_url,
            fixture_generator(),
            fixture_source(),
            fixture_exports(),
            Vec::new(),
            source_bytes,
        )
    }

    fn fixture_exports() -> OmenaSifExportsV1 {
        OmenaSifExportsV1 {
            variables: vec![OmenaSifVariableExportV1 {
                name: "$color".to_string(),
                defaulted: true,
                value_repr: Some("red".to_string()),
            }],
            mixins: vec![OmenaSifCallableExportV1 {
                name: "button".to_string(),
                parameters: vec![OmenaSifParameterV1 {
                    name: "$variant".to_string(),
                    default_value_repr: Some("primary".to_string()),
                    variadic: false,
                }],
                accepts_content: true,
            }],
            functions: Vec::new(),
            placeholders: vec![OmenaSifPlaceholderExportV1 {
                name: "%surface".to_string(),
            }],
            forwards: vec![OmenaSifForwardExportV1 {
                canonical_url: "pkg:design-system/_colors.scss".to_string(),
                prefix: None,
                show: vec!["$color".to_string()],
                hide: Vec::new(),
            }],
        }
    }
}
