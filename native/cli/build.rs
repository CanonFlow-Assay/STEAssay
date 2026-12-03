use std::process::Command;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo:rerun-if-env-changed=RUSTC");
    let compiler = std::env::var_os("RUSTC").ok_or("Cargo did not supply RUSTC")?;
    let version = Command::new(compiler).arg("--version").output()?;
    if !version.status.success() {
        return Err("Could not identify the Rust compiler.".into());
    }
    println!(
        "cargo:rustc-env=STE_ASSAY_RUSTC={}",
        String::from_utf8(version.stdout)?.trim()
    );
    println!(
        "cargo:rustc-env=STE_ASSAY_TARGET={}",
        std::env::var("TARGET")?
    );
    Ok(())
}
