mod analysis;
mod config;
mod markdown;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub use analysis::Analyzer;
pub use config::{BaselineEntry, Configuration, Glossary, Policy, Profile, Rules, Vocabulary};

pub const RULES_JSON: &str = include_str!("../rules.json");

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
pub enum RuleId {
    #[serde(rename = "STE-S01")]
    SentenceLength,
    #[serde(rename = "STE-S02")]
    EmptyHeading,
    #[serde(rename = "STE-S03")]
    Abbreviation,
    #[serde(rename = "STE-S04")]
    BannedTerm,
    #[serde(rename = "STE-S05")]
    PassiveVoice,
    #[serde(rename = "STE-S06")]
    MultipleActions,
    #[serde(rename = "STE-S08")]
    DeprecatedTerm,
    #[serde(rename = "STE-S09")]
    RequirementModal,
    #[serde(rename = "STE-S10")]
    Terminology,
}

impl RuleId {
    pub const fn severity(self) -> Severity {
        match self {
            Self::SentenceLength
            | Self::EmptyHeading
            | Self::Abbreviation
            | Self::BannedTerm
            | Self::DeprecatedTerm => Severity::Blocking,
            Self::PassiveVoice
            | Self::MultipleActions
            | Self::RequirementModal
            | Self::Terminology => Severity::Advisory,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Blocking,
    Advisory,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize)]
pub struct Position {
    pub line: usize,
    pub column: usize,
    #[serde(rename = "text", skip_serializing_if = "Option::is_none")]
    pub heading_text: Option<&'static str>,
}

impl Position {
    const fn new(line: usize, column: usize) -> Self {
        Self {
            line,
            column,
            heading_text: None,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Observation {
    pub rule_id: RuleId,
    pub severity: Severity,
    pub message: String,
    pub path: String,
    pub position: Position,
    pub span: Span,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub replacement: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Finding {
    pub rule_id: RuleId,
    pub severity: Severity,
    pub message: String,
    pub path: String,
    pub position: Position,
    pub fingerprint: String,
    pub baseline: bool,
}

impl Observation {
    pub fn bind(self, policy: &Policy) -> Result<Finding, serde_json::Error> {
        let identity = serde_json::json!({
            "ruleId": self.rule_id,
            "path": self.path,
            "position": self.position,
            "message": self.message,
        });
        let fingerprint = sha256(canonical(&identity)?);
        let baseline = policy.profile == Profile::Converge
            && policy
                .baseline
                .iter()
                .any(|entry| entry.fingerprint == fingerprint);
        Ok(Finding {
            rule_id: self.rule_id,
            severity: self.severity,
            message: self.message,
            path: self.path,
            position: self.position,
            fingerprint,
            baseline,
        })
    }
}

pub fn canonical(value: &(impl Serialize + ?Sized)) -> Result<String, serde_json::Error> {
    serde_json::to_string_pretty(&serde_json::to_value(value)?).map(|mut formatted| {
        formatted.push('\n');
        formatted
    })
}

pub fn sha256(bytes: impl AsRef<[u8]>) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

pub(crate) fn utf16_len(value: &str) -> usize {
    value.encode_utf16().count()
}
