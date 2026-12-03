mod commands;
mod evidence;
mod publish;
mod scope;

use std::{
    io::{self, Write},
    path::PathBuf,
    process::ExitCode,
};

use clap::{Parser, Subcommand};
use evidence::{Mode, Receipt, Verdict};
use steassay_core::{RULES_JSON, canonical};

#[derive(Parser)]
#[command(version, about)]
struct Args {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Check local toolchain and configuration readiness.
    Doctor {
        path: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Analyze Markdown without executing required commands.
    Scan {
        path: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Verify Markdown and execute the literal commands in a trusted policy.
    Verify {
        path: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Show the documented rule catalogue.
    Catalog,
    /// Explain a rule and its evidence boundary.
    Explain { rule: String },
}

fn main() -> ExitCode {
    let mut output = io::stdout().lock();
    match run(Args::parse().command, &mut output) {
        Ok(code) => ExitCode::from(code),
        Err(error) => {
            eprintln!("ToolFailure: {error}");
            ExitCode::from(2)
        }
    }
}

fn run(command: Command, output: &mut impl Write) -> io::Result<u8> {
    let (mode, path, json) = match command {
        Command::Doctor { path, json } => (Mode::Doctor, path, json),
        Command::Scan { path, json } => (Mode::Scan, path, json),
        Command::Verify { path, json } => (Mode::Verify, path, json),
        Command::Catalog => {
            output.write_all(RULES_JSON.as_bytes())?;
            return Ok(0);
        }
        Command::Explain { rule } => {
            let rules: Vec<serde_json::Value> = serde_json::from_str(RULES_JSON)?;
            if let Some(found) = rules
                .iter()
                .find(|entry| entry.get("id").and_then(serde_json::Value::as_str) == Some(&rule))
            {
                output.write_all(canonical(found)?.as_bytes())?;
                return Ok(0);
            }
            eprintln!("Unknown rule {rule}.");
            return Ok(64);
        }
    };
    let mut receipt = Receipt::new(mode).map_err(io::Error::other)?;
    evidence::scrutinize(&mut receipt, &path);
    if json {
        output.write_all(canonical(&receipt)?.as_bytes())?;
    } else {
        writeln!(
            output,
            "{:?} authoritative={}",
            receipt.verdict, receipt.authoritative
        )?;
        writeln!(
            output,
            "{} findings · {} scanned · {} excluded",
            receipt.findings.len(),
            receipt.scope.scanned_paths.len(),
            receipt.scope.excluded_paths.len()
        )?;
        for finding in &receipt.findings {
            writeln!(
                output,
                "{}:{}:{} · {:?} · {}",
                finding.path,
                finding.position.line,
                finding.position.column,
                finding.rule_id,
                finding.message
            )?;
        }
        for reason in &receipt.authority_limitations {
            writeln!(output, "{reason}")?;
        }
    }
    let exit = match receipt.verdict {
        Verdict::Pass => 0,
        Verdict::Fail => 1,
        Verdict::Inconclusive if mode == Mode::Doctor => 0,
        Verdict::Inconclusive | Verdict::ToolFailure => 2,
    };
    Ok(exit)
}
