//! The `aterm-helper` programs for servers, embedded by `build.rs`.

use core_ssh::HelperBinary;

/// Empty in development builds made without `scripts/build-helper.sh`.
pub static HELPER_BINARIES: &[HelperBinary] =
    include!(concat!(env!("OUT_DIR"), "/helper_binaries.rs"));

#[cfg(test)]
mod tests {
    use super::*;

    /// Place and values of the processor type in an ELF file.
    const ELF_MACHINE: usize = 18;
    const ELF_MACHINES: [(&str, u8); 2] = [("x86_64", 62), ("aarch64", 183)];

    /// Set by GitHub Actions, which builds the helpers first.
    const CI: &str = "CI";

    #[test]
    fn every_helper_is_for_its_processor() {
        if std::env::var_os(CI).is_some() {
            assert_eq!(HELPER_BINARIES.len(), ELF_MACHINES.len());
        }
        for binary in HELPER_BINARIES {
            assert!(binary.bytes.starts_with(b"\x7fELF"), "{}", binary.arch);
            let machine = (binary.arch, binary.bytes[ELF_MACHINE]);
            assert!(ELF_MACHINES.contains(&machine), "{machine:?}");
            assert_eq!(binary.sha256.len(), 64);
        }
    }
}
