//! Spec entry point for the unified executable and its installed alias.
use std::ffi::OsString;

pub enum Invocation<'a> {
    /// The arguments after `vibe spec`.
    Subcommand(&'a [OsString]),
    /// The complete process argv when this executable is named `vibe-spec`.
    Alias(&'a [OsString]),
}

/// Keep cross-crate orchestration here. Spec owns its parser and the standalone
/// binary can use it without the unified executable's Flow adapters.
pub fn run(invocation: Invocation<'_>) -> u8 {
    let normalized;
    let argv: &[OsString] = match invocation {
        Invocation::Subcommand(args) => {
            if std::env::var_os("VIBE_SPEC_BIN").is_some() {
                eprintln!("vibe: VIBE_SPEC_BIN is deprecated and ignored; spec runs inside vibe");
            }
            normalized = [OsString::from("vibe-spec")]
                .into_iter()
                .chain(args.iter().cloned())
                .collect::<Vec<_>>();
            &normalized
        }
        Invocation::Alias(argv) => argv,
    };
    vibe_spec::run_process(argv)
}
