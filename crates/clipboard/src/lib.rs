#![forbid(unsafe_code)]

use std::borrow::Cow;
use std::io::{BufRead, Write};

use arboard::ImageData;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;

const MAX_IMAGE_BYTES: usize = 32 * 1024 * 1024;
const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];

pub trait ClipboardSink {
    fn set_image(&mut self, image: ImageData<'_>) -> Result<(), String>;
}

impl ClipboardSink for arboard::Clipboard {
    fn set_image(&mut self, image: ImageData<'_>) -> Result<(), String> {
        arboard::Clipboard::set_image(self, image).map_err(|error| error.to_string())
    }
}

impl<T: ClipboardSink + ?Sized> ClipboardSink for &mut T {
    fn set_image(&mut self, image: ImageData<'_>) -> Result<(), String> {
        (**self).set_image(image)
    }
}

pub fn serve<I: BufRead, O: Write, S: ClipboardSink>(
    input: I,
    mut output: O,
    mut sink: S,
) -> std::io::Result<()> {
    writeln!(output, "ready")?;
    output.flush()?;
    for line in input.lines() {
        match write_png(&mut sink, &line?) {
            Ok(()) => writeln!(output, "ok")?,
            Err(message) => writeln!(output, "err {message}")?,
        }
        output.flush()?;
    }
    Ok(())
}

fn write_png<S: ClipboardSink>(sink: &mut S, line: &str) -> Result<(), String> {
    let bytes = STANDARD
        .decode(line.trim())
        .map_err(|error| format!("invalid base64: {error}"))?;
    if bytes.is_empty() || bytes.len() > MAX_IMAGE_BYTES {
        return Err(format!("image size {} is out of range", bytes.len()));
    }
    if bytes.get(..PNG_SIGNATURE.len()) != Some(&PNG_SIGNATURE[..]) {
        return Err("the image is not a png".to_owned());
    }
    let decoded = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)
        .map_err(|error| format!("cannot decode the png: {error}"))?
        .to_rgba8();
    let image = ImageData {
        width: decoded.width() as usize,
        height: decoded.height() as usize,
        bytes: Cow::Owned(decoded.into_raw()),
    };
    sink.set_image(image)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    const PNG_1X1: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";

    #[derive(Default)]
    struct FakeSink {
        images: Vec<ImageData<'static>>,
    }

    impl ClipboardSink for FakeSink {
        fn set_image(&mut self, image: ImageData<'_>) -> Result<(), String> {
            self.images.push(image.to_owned_img());
            Ok(())
        }
    }

    fn run(lines: &[&str]) -> (FakeSink, String) {
        let input = format!("{}\n", lines.join("\n"));
        let mut output = Vec::new();
        let mut sink = FakeSink::default();
        serve(Cursor::new(input), &mut output, &mut sink).unwrap();
        (sink, String::from_utf8(output).unwrap())
    }

    #[test]
    fn a_valid_png_is_written_and_acknowledged() {
        let (sink, output) = run(&[PNG_1X1]);
        assert_eq!(sink.images.len(), 1);
        assert_eq!(sink.images[0].width, 1);
        assert_eq!(sink.images[0].height, 1);
        assert_eq!(sink.images[0].bytes.len(), 4);
        assert_eq!(output, "ready\nok\n");
    }

    #[test]
    fn several_lines_are_handled_in_order() {
        let (sink, output) = run(&[PNG_1X1, "not base64", PNG_1X1]);
        assert_eq!(sink.images.len(), 2);
        let lines: Vec<&str> = output.lines().collect();
        assert_eq!(lines.len(), 4);
        assert_eq!(lines[0], "ready");
        assert_eq!(lines[1], "ok");
        assert!(lines[2].starts_with("err invalid base64"));
        assert_eq!(lines[3], "ok");
    }

    #[test]
    fn a_non_png_payload_is_rejected() {
        let payload = STANDARD.encode(b"hello world");
        let (sink, output) = run(&[&payload]);
        assert!(sink.images.is_empty());
        assert_eq!(output.lines().nth(1), Some("err the image is not a png"));
    }

    #[test]
    fn an_oversized_payload_is_rejected() {
        let payload = STANDARD.encode(vec![0u8; MAX_IMAGE_BYTES + 1]);
        let (sink, output) = run(&[&payload]);
        assert!(sink.images.is_empty());
        assert_eq!(
            output.lines().nth(1),
            Some("err image size 33554433 is out of range")
        );
    }

    #[test]
    fn a_broken_sink_reports_the_error_and_keeps_reading() {
        struct Broken;
        impl ClipboardSink for Broken {
            fn set_image(&mut self, _: ImageData<'_>) -> Result<(), String> {
                Err("clipboard is busy".to_owned())
            }
        }
        let input = format!("{PNG_1X1}\n");
        let mut output = Vec::new();
        serve(Cursor::new(input), &mut output, Broken).unwrap();
        let output = String::from_utf8(output).unwrap();
        assert_eq!(output.lines().nth(1), Some("err clipboard is busy"));
    }
}
