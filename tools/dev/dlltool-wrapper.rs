//! Development-only shim for building with Rust's GNU toolchain on Windows.
//!
//! rustc passes `--temp-prefix <dll>.dll:`. Newer MinGW binutils builds cannot
//! create files with `:` in their names on Windows, so dlltool fails to read
//! back its own temporary object files. This wrapper replaces the trailing
//! colon with an underscore before forwarding the call to the real dlltool.
//! It is NOT part of DopeHub and is never shipped to users.

use std::env;
use std::ffi::OsString;
use std::process::{Command, exit};

fn main() {
    let exe = env::current_exe().expect("current_exe");
    let real = exe
        .parent()
        .expect("exe dir")
        .join("..")
        .join("w64devkit")
        .join("w64devkit")
        .join("bin")
        .join("dlltool.exe");
    let mut args: Vec<OsString> = Vec::new();
    let mut expect_prefix = false;
    for arg in env::args_os().skip(1) {
        let mut text = arg.to_string_lossy().into_owned();
        if expect_prefix {
            if let Some(stripped) = text.strip_suffix(':') {
                text = format!("{stripped}_");
            }
            expect_prefix = false;
        } else if let Some(value) = text.strip_prefix("--temp-prefix=") {
            let fixed = value.strip_suffix(':').map(|v| format!("{v}_")).unwrap_or_else(|| value.to_string());
            text = format!("--temp-prefix={fixed}");
        } else if text == "--temp-prefix" {
            expect_prefix = true;
        }
        args.push(OsString::from(text));
    }
    match Command::new(&real).args(&args).status() {
        Ok(status) => exit(status.code().unwrap_or(1)),
        Err(error) => {
            eprintln!("dlltool shim: cannot run {}: {error}", real.display());
            exit(1);
        }
    }
}
