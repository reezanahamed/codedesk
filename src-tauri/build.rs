//! Build script: the Tauri context, and the helpers for servers with their checksums.

use std::error::Error;
use std::path::Path;
use std::{env, fs};

use sha2::{Digest, Sha256};

/// Where `scripts/build-helper.sh` puts them.
const HELPERS: &str = "helpers";
const ARCHITECTURES: [&str; 2] = ["x86_64", "aarch64"];

fn main() -> Result<(), Box<dyn Error>> {
    tauri_build::build();
    embed_helpers()
}

/// Writes a list for `src/helper_binaries.rs`. Without built helpers it is empty, which
/// is fine for tests but not for a release.
fn embed_helpers() -> Result<(), Box<dyn Error>> {
    println!("cargo::rerun-if-changed={HELPERS}");
    let folder = Path::new(&env::var("CARGO_MANIFEST_DIR")?).join(HELPERS);
    let mut list = String::from("&[");
    for arch in ARCHITECTURES {
        let path = folder.join(format!("aterm-helper-{arch}"));
        let Ok(bytes) = fs::read(&path) else {
            let message = format!("no aterm-helper for {arch}: run scripts/build-helper.sh");
            if env::var("PROFILE")? == "release" {
                return Err(message.into());
            }
            println!("cargo::warning={message}");
            continue;
        };
        let digest = Sha256::digest(&bytes);
        let sha256: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
        list += &format!(
            "HelperBinary {{ arch: {arch:?}, sha256: {sha256:?}, bytes: include_bytes!({path:?}) }},"
        );
    }
    list.push(']');
    let out = Path::new(&env::var("OUT_DIR")?).join("helper_binaries.rs");
    fs::write(out, list)?;
    Ok(())
}
