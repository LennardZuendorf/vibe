//! `vibe memory`: embedded `vibe-spec memory` argv/stdio adapter.
use std::ffi::OsString;

pub fn memory(args: &[OsString]) -> u8 {
    let mut argv = vec![OsString::from("vibe-spec"), OsString::from("memory")];
    argv.extend_from_slice(args);
    vibe_spec::run_process(&argv)
}
