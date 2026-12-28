//! Tiny GIT_ASKPASS helper used for publishing from a sandboxed terminal where
//! spawning a Git shell credential helper is not possible. Reads the token from
//! environment variables; never prints it to logs. Not part of DopeHub.
use std::env;

fn main() {
    let prompt = env::args().nth(1).unwrap_or_default().to_ascii_lowercase();
    if prompt.contains("username") {
        print!("{}", env::var("DOPE_GIT_USERNAME").unwrap_or_default());
    } else {
        print!("{}", env::var("DOPE_GIT_TOKEN").unwrap_or_default());
    }
}
