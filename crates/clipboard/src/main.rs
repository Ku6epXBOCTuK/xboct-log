#![forbid(unsafe_code)]

use std::io::{self, BufWriter};
use std::process::ExitCode;

use xboct_log_clipboard::serve;

fn main() -> ExitCode {
    let clipboard = match arboard::Clipboard::new() {
        Ok(clipboard) => clipboard,
        Err(error) => {
            eprintln!("xboct-log-clipboard: cannot open the clipboard: {error}");
            return ExitCode::FAILURE;
        }
    };
    let input = io::stdin().lock();
    let output = BufWriter::new(io::stdout().lock());
    match serve(input, output, clipboard) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("xboct-log-clipboard: {error}");
            ExitCode::FAILURE
        }
    }
}
