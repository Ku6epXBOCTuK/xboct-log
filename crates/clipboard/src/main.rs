#![forbid(unsafe_code)]

use std::io::{self, BufReader, BufWriter};

use xboct_log_clipboard::serve;

fn main() {
    let clipboard = match arboard::Clipboard::new() {
        Ok(clipboard) => clipboard,
        Err(error) => {
            eprintln!("xboct-log-clipboard: cannot open the clipboard: {error}");
            std::process::exit(1);
        }
    };
    let input = BufReader::new(io::stdin().lock());
    let output = BufWriter::new(io::stdout().lock());
    if let Err(error) = serve(input, output, clipboard) {
        eprintln!("xboct-log-clipboard: {error}");
    }
}
