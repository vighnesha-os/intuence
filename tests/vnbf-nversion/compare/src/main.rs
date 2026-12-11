//! `vnbf-nversion`: VNBF's two parsers compared (TASKS item 164). A thin client of the library's
//! [`vnbf_nversion::cli::cli`], whose documentation gives the arguments; `cargo xtask
//! vnbf-nversion` calls the same function in process.
#![forbid(unsafe_code)]

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match vnbf_nversion::cli::cli(&args) {
        Ok(done) => {
            print!("{}", done.report);
            if done.agreed {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }
        Err(e) => {
            eprintln!("vnbf-nversion: {e}");
            ExitCode::from(2)
        }
    }
}
