//! Development-only windres wrapper. GNU windres for MinGW 14 passes `-I<dir>`
//! to its preprocessor without quoting; paths containing spaces therefore break.
//! This shim quotes such include paths before forwarding to the real tool.
//! Not part of DopeHub.

use std::env;
use std::ffi::OsString;
use std::path::PathBuf;
use std::process::{exit, Command};

fn main() {
    let wrapper = env::current_exe().expect("current_exe");
    let tools_dir = wrapper.parent().unwrap().parent().unwrap().to_path_buf();
    let real = env::var_os("DOPE_REAL_WINDRES")
        .map(PathBuf::from)
        .unwrap_or_else(|| tools_dir.join("w64devkit21").join("w64devkit").join("bin").join("windres.exe"));
    let args: Vec<OsString> = env::args_os()
        .skip(1)
        .map(|arg| {
            let text = arg.to_string_lossy().into_owned();
            if text.starts_with("-I") && text.len() > 2 && !text.starts_with("-I\"") && text[2..].contains(char::is_whitespace) {
                OsString::from(format!("-I\"{}\"", &text[2..]))
            } else {
                arg
            }
        })
        .collect();
    // Unset absolute CC/CXX paths: windres concatenates its preprocessor
    // command without quoting, while plain `gcc` is resolved through PATH.
    match Command::new(&real)
        .args(&args)
        .env("CC", "gcc")
        .env("CXX", "g++")
        .status()
    {
        Ok(status) => exit(status.code().unwrap_or(1)),
        Err(error) => {
            eprintln!("windres shim: cannot run {}: {error}", real.display());
            exit(1);
        }
    }
}
