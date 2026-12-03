use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

use serde_json::{Value, json};

const POLICY: &str = include_str!("../../example/.steassay.json");
const GLOSSARY: &str = include_str!("../../example/glossary.json");
const VOCABULARY: &str = include_str!("../../example/vocabulary.json");

fn fixture(text: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    fs::create_dir(path.join("docs")).unwrap();
    fs::write(path.join(".steassay.json"), POLICY).unwrap();
    fs::write(path.join("glossary.json"), GLOSSARY).unwrap();
    fs::write(path.join("vocabulary.json"), VOCABULARY).unwrap();
    fs::write(path.join("docs/guide.md"), text).unwrap();
    dir
}

fn configure(path: &Path, field: &str, value: Value) {
    let policy = path.join(".steassay.json");
    let mut data: Value = serde_json::from_slice(&fs::read(&policy).unwrap()).unwrap();
    data[field] = value;
    fs::write(policy, serde_json::to_vec(&data).unwrap()).unwrap();
}

fn run(mode: &str, path: &Path) -> (Output, Value) {
    let output = Command::new(env!("CARGO_BIN_EXE_ste-assay"))
        .arg(mode)
        .arg(path)
        .arg("--json")
        .env("STE_ASSAY_CLOCK", "2026-11-14T00:00:00Z")
        .output()
        .unwrap();
    let receipt = serde_json::from_slice(&output.stdout)
        .unwrap_or_else(|error| panic!("{error}: {:?}", output));
    (output, receipt)
}

#[test]
fn supplied_project_passes_offline_and_binds_source_and_rust_identity() {
    let project = fixture("# Restart the service\n\nOpen the API panel.\n");
    let (output, receipt) = run("verify", project.path());
    assert!(output.status.success(), "{receipt:#}");
    assert_eq!(receipt["verdict"], "Pass");
    assert_eq!(receipt["authoritative"], true);
    assert_eq!(receipt["schemaVersion"], 3);
    assert_eq!(receipt["analysisDepth"], "L2-Structural");
    assert_eq!(receipt["toolchain"]["runtime"], "native-rust");
    assert_eq!(receipt["scope"]["scannedPaths"], json!(["docs/guide.md"]));
    assert_eq!(
        fs::read(project.path().join(".ste-assay/receipt.json")).unwrap(),
        output.stdout
    );
    assert!(project.path().join(".ste-assay/report.sarif").is_file());
}

#[test]
fn existing_baseline_fingerprints_stay_visible() {
    let project = fixture("# Terms\n\nOpen the whitelist.\n");
    let (_, original) = run("scan", project.path());
    assert_eq!(original["verdict"], "Fail");
    assert_eq!(original["findings"][0]["ruleId"], "STE-S08");
    let fingerprint = original["findings"][0]["fingerprint"].clone();
    configure(project.path(), "profile", json!("converge"));
    configure(
        project.path(),
        "baseline",
        json!([{
            "fingerprint":fingerprint,
            "rationale":"Retain reviewed migration debt.",
            "reviewedBy":"Acceptance specimen"
        }]),
    );
    let (_, accepted) = run("verify", project.path());
    assert_eq!(accepted["verdict"], "Pass");
    assert_eq!(accepted["findings"][0]["baseline"], true);
}

#[test]
fn scan_cannot_pass_a_required_command_and_verify_can() {
    let project = fixture("# Guide\n\nOpen the API panel.\n");
    configure(
        project.path(),
        "requiredCommands",
        json!([[env!("CARGO_BIN_EXE_ste-assay"), "--version"]]),
    );
    let (_, scan) = run("scan", project.path());
    assert_eq!(scan["verdict"], "Inconclusive");
    assert_eq!(scan["requiredCommands"][0]["status"], "NotRun");
    let (_, verified) = run("verify", project.path());
    assert_eq!(verified["verdict"], "Pass", "{verified:#}");
    assert_eq!(verified["requiredCommands"][0]["status"], "Passed");
    assert!(verified["requiredCommands"][0]["outputDigest"].is_string());
}

#[test]
fn malformed_markdown_or_unavailable_commands_never_grant_authority() {
    let project = fixture("# Guide\n\nOpen the API panel.\n");
    configure(
        project.path(),
        "requiredCommands",
        json!([["ste-assay-missing-qualified-executable"]]),
    );
    let (failed, observation) = run("verify", project.path());
    assert_eq!(failed.status.code(), Some(2));
    assert_eq!(observation["requiredCommands"][0]["status"], "Unavailable");
    assert_eq!(observation["verdict"], "ToolFailure");
    fs::write(project.path().join("docs/guide.md"), "\u{0000}").unwrap();
    let (_, malformed) = run("verify", project.path());
    assert_eq!(malformed["verdict"], "Inconclusive");
    assert_eq!(malformed["requiredCommands"][0]["status"], "NotRun");
    assert_eq!(malformed["authoritative"], false);
}

#[test]
#[ignore = "Executed as a subprocess by the freshness acceptance case"]
fn modify_project() {
    fs::write("docs/new.md", "# New material\n\nAdded.\n").unwrap();
}

#[test]
fn verification_reobserves_membership_after_the_real_command() {
    let project = fixture("# Guide\n\nOpen the API panel.\n");
    let test = std::env::current_exe().unwrap();
    configure(
        project.path(),
        "requiredCommands",
        json!([[test, "--exact", "modify_project", "--ignored"]]),
    );
    let (_, receipt) = run("verify", project.path());
    assert!(project.path().join("docs/new.md").is_file());
    assert_eq!(
        receipt["requiredCommands"][0]["status"], "Passed",
        "{receipt:#}"
    );
    assert_eq!(receipt["verdict"], "Inconclusive");
    assert_eq!(receipt["scope"]["scannedPaths"], json!(["docs/guide.md"]));
}

#[test]
fn an_artifact_hardlink_cannot_change_the_original() {
    let source = "# Guide\n\nOpen the API panel.\n";
    let project = fixture(source);
    let output = project.path().join(".ste-assay");
    fs::create_dir(&output).unwrap();
    let input = project.path().join("docs/guide.md");
    fs::hard_link(&input, output.join("report.sarif")).unwrap();
    let (result, receipt) = run("verify", project.path());
    assert_eq!(result.status.code(), Some(2));
    assert_eq!(receipt["verdict"], "ToolFailure");
    assert_eq!(fs::read_to_string(&input).unwrap(), source);
    assert!(!output.join("receipt.json").exists());
}
