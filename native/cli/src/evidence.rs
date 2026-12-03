use std::path::Path;

use chrono::{DateTime, SecondsFormat, Utc};
use serde::Serialize;
use serde_json::{Value, json};
use steassay_core::{Analyzer, Finding, RULES_JSON, Severity, canonical, sha256};

use crate::{
    commands::{CommandReceipt, Status},
    scope::{self, Loaded, Scope, Target},
};

pub(crate) const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Copy, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Mode {
    Doctor,
    Scan,
    Verify,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub(crate) enum Verdict {
    Pass,
    Fail,
    Inconclusive,
    ToolFailure,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Receipt {
    schema_version: u8,
    command: Mode,
    generated_at: String,
    tool: Value,
    toolchain: Value,
    analysis_depth: &'static str,
    configuration: Option<Value>,
    source: Value,
    pub scope: Scope,
    pub findings: Vec<Finding>,
    findings_digest: String,
    required_commands: Vec<CommandReceipt>,
    pub verdict: Verdict,
    pub authoritative: bool,
    pub authority_limitations: Vec<String>,
}

impl Receipt {
    pub fn new(mode: Mode) -> Result<Self, String> {
        let now = match std::env::var("STE_ASSAY_CLOCK") {
            Ok(text) => DateTime::parse_from_rfc3339(&text)
                .map_err(|_| "STE_ASSAY_CLOCK must be an ISO-8601 timestamp.".to_owned())?
                .to_utc(),
            Err(_) => Utc::now(),
        };
        Ok(Self {
            schema_version: 3,
            command: mode,
            generated_at: now.to_rfc3339_opts(SecondsFormat::Millis, true),
            tool: json!({"name":"ste-assay","version":VERSION}),
            toolchain: json!({"runtime":"native-rust","rustc":env!("STE_ASSAY_RUSTC"),"target":env!("STE_ASSAY_TARGET")}),
            analysis_depth: "L2-Structural",
            configuration: None,
            source: json!({"contentDigest":null}),
            scope: Scope::default(),
            findings: Vec::new(),
            findings_digest: sha256("[]\n"),
            required_commands: Vec::new(),
            verdict: Verdict::Inconclusive,
            authoritative: false,
            authority_limitations: Vec::new(),
        })
    }

    pub fn failure(&mut self, reason: impl Into<String>) {
        self.verdict = Verdict::ToolFailure;
        self.authoritative = false;
        self.authority_limitations.push(reason.into());
    }
}

pub(crate) fn evaluate(receipt: &mut Receipt, target: &Target) -> Vec<std::path::PathBuf> {
    let loaded = match scope::load(&target.root) {
        Ok(loaded) => loaded,
        Err(error) => {
            receipt.authority_limitations.push(error);
            return Vec::new();
        }
    };
    let mode = receipt.command;
    let [policy, glossary, vocabulary] = &loaded.files;
    let [policy_hash, glossary_hash, vocabulary_hash] = &loaded.hashes;
    receipt.configuration = Some(json!({
        "policyPath":scope::relative(&target.root,policy), "policyDigest":policy_hash,
        "glossaryPath":scope::relative(&target.root,glossary), "glossaryDigest":glossary_hash,
        "vocabularyPath":scope::relative(&target.root,vocabulary), "vocabularyDigest":vocabulary_hash,
        "ruleCatalogDigest":sha256(RULES_JSON), "profile":loaded.data.policy.profile,
    }));
    if mode == Mode::Doctor {
        receipt
            .authority_limitations
            .push("Doctor checks configuration readiness and makes no compliance claim.".into());
        return loaded.files.into();
    }
    if let Err(error) = analyze(receipt, target, &loaded) {
        receipt.failure(error);
    }
    loaded.files.into()
}

fn analyze(receipt: &mut Receipt, target: &Target, loaded: &Loaded) -> Result<(), String> {
    let snapshot = match scope::observe(target, &loaded.data.policy) {
        Ok(snapshot) => snapshot,
        Err(reason) => {
            receipt.authority_limitations.push(reason);
            return Ok(());
        }
    };
    let analyzer = Analyzer::new(&loaded.data).map_err(|error| error.to_string())?;
    let mut invalid = Vec::new();
    for source in &snapshot.sources {
        match analyzer.observe(&source.path, &source.text) {
            Ok(observed) => {
                for finding in observed {
                    receipt.findings.push(
                        finding
                            .bind(&loaded.data.policy)
                            .map_err(|error| error.to_string())?,
                    );
                }
            }
            Err(reason) => {
                receipt.authority_limitations.push(reason);
                invalid.push(source.path.clone());
            }
        }
    }
    let verify = receipt.command == Mode::Verify;
    receipt.required_commands = loaded
        .data
        .policy
        .required_commands
        .iter()
        .filter_map(|args| {
            CommandReceipt::collect(args, verify && invalid.is_empty(), &target.root)
        })
        .collect();
    if verify && !loaded.data.policy.required_commands.is_empty() && invalid.is_empty() {
        validate_freshness(receipt, target, loaded, &snapshot);
    }
    receipt.source = json!({"contentDigest":snapshot.digest});
    receipt.scope = snapshot.scope;
    for path in invalid {
        receipt
            .scope
            .scanned_paths
            .retain(|candidate| candidate != &path);
        receipt.scope.unloaded_paths.push(path);
        receipt.scope.complete = false;
    }
    receipt.scope.unloaded_paths.sort_unstable();
    receipt.findings_digest =
        sha256(canonical(&receipt.findings).map_err(|error| error.to_string())?);
    decide(receipt);
    Ok(())
}

fn validate_freshness(
    receipt: &mut Receipt,
    target: &Target,
    loaded: &Loaded,
    before: &scope::Snapshot,
) {
    let reobserve = || -> Result<bool, String> {
        let after_target = Target::open(&target.requested).map_err(|error| error.to_string())?;
        if !target.same_root(&after_target) {
            return Ok(false);
        }
        let config = scope::load(&target.root)?;
        let after = scope::observe(&after_target, &config.data.policy)?;
        Ok(loaded.hashes == config.hashes
            && before.scope == after.scope
            && before.digest == after.digest)
    };
    if !matches!(reobserve(), Ok(true)) {
        receipt.authority_limitations.push("Markdown scope or configured inputs changed or became unavailable while required commands ran. Run a fresh verification.".into());
    }
}

fn decide(receipt: &mut Receipt) {
    if !receipt.scope.complete {
        receipt
            .authority_limitations
            .push("The requested Markdown scope is incomplete.".into());
    }
    for command in &receipt.required_commands {
        if command.status != Status::Passed {
            receipt.authority_limitations.push(format!(
                "Required command {} has status {:?}.",
                command.executable, command.status
            ));
        }
    }
    if receipt
        .required_commands
        .iter()
        .any(|command| command.status == Status::Unavailable)
    {
        receipt.verdict = Verdict::ToolFailure;
    } else if !receipt.authority_limitations.is_empty() {
        receipt.verdict = Verdict::Inconclusive;
    } else if receipt
        .findings
        .iter()
        .any(|finding| finding.severity == Severity::Blocking && !finding.baseline)
    {
        receipt.verdict = Verdict::Fail;
        receipt
            .authority_limitations
            .push("Blocking findings were observed in the configured scope.".into());
    } else {
        receipt.verdict = Verdict::Pass;
        receipt.authoritative = true;
        receipt.authority_limitations.push("The verdict covers the observed Markdown, pinned rule catalogue, policy, and required commands.".into());
    }
    receipt.authority_limitations.sort_unstable();
}

pub(crate) fn sarif(receipt: &Receipt) -> Result<Value, serde_json::Error> {
    let catalogue: Vec<Value> = serde_json::from_str(RULES_JSON)?;
    let rules: Vec<Value> = catalogue.iter().map(|rule| json!({
        "id":rule["id"], "shortDescription":{"text":rule["title"]},
        "defaultConfiguration":{"level":if rule["severity"] == "blocking" {"error"} else {"warning"}}
    })).collect();
    let results: Vec<Value> = receipt.findings.iter().map(|finding| json!({
        "ruleId": finding.rule_id,
        "level": if finding.severity == Severity::Blocking {"error"} else {"warning"},
        "message":{"text":finding.message},
        "locations":[{"physicalLocation":{
            "artifactLocation":{"uri": finding.path},
            "region":{"startLine":finding.position.line,"startColumn":finding.position.column}
        }}]
    })).collect();
    Ok(json!({
        "version":"2.1.0",
        "$schema":"https://json.schemastore.org/sarif-2.1.0.json",
        "runs":[{"tool":{"driver":{"name":"STEAssay","version":VERSION,"rules":rules}},"results":results}]
    }))
}

pub(crate) fn scrutinize(receipt: &mut Receipt, path: &Path) {
    match Target::open(path) {
        Ok(target) => {
            let config_paths = evaluate(receipt, &target);
            if let Err(error) = crate::publish::write(&target, &config_paths, receipt) {
                receipt.failure(format!("Evidence artifacts are unavailable: {error}"));
            }
        }
        Err(error) => receipt.failure(format!("Cannot open the target: {error}")),
    }
}
