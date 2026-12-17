#![forbid(unsafe_code)]

use std::borrow::Cow;
use std::io::{self, ErrorKind, Read, Write};

use arboard::ImageData;

const MAX_IMAGE_BYTES: usize = 32 * 1024 * 1024;
const FRAME_HEADER_BYTES: usize = 4;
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

pub fn serve<I: Read, O: Write, S: ClipboardSink>(
    mut input: I,
    mut output: O,
    mut sink: S,
) -> io::Result<()> {
    writeln!(output, "ready")?;
    output.flush()?;
    while let Some(payload) = read_frame(&mut input)? {
        match write_png(&mut sink, &payload) {
            Ok(()) => writeln!(output, "ok")?,
            Err(message) => writeln!(output, "err {message}")?,
        }
        output.flush()?;
    }
    Ok(())
}

fn read_frame<R: Read>(input: &mut R) -> io::Result<Option<Vec<u8>>> {
    let mut header = [0u8; FRAME_HEADER_BYTES];
    let mut filled = 0;
    while filled < header.len() {
        match input.read(&mut header[filled..]) {
            Ok(0) if filled == 0 => return Ok(None),
            Ok(0) => {
                return Err(io::Error::new(
                    ErrorKind::UnexpectedEof,
                    "truncated frame header",
                ));
            }
            Ok(bytes) => filled += bytes,
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
    let length = u32::from_be_bytes(header);
    if length > MAX_IMAGE_BYTES as u32 {
        return Err(io::Error::new(
            ErrorKind::InvalidData,
            format!("frame size {length} exceeds maximum {MAX_IMAGE_BYTES}"),
        ));
    }
    let mut payload = vec![0u8; length as usize];
    if let Err(error) = input.read_exact(&mut payload) {
        if error.kind() == ErrorKind::UnexpectedEof {
            return Err(io::Error::new(
                ErrorKind::UnexpectedEof,
                format!("truncated frame payload: expected {length} bytes"),
            ));
        }
        return Err(error);
    }
    Ok(Some(payload))
}

fn write_png<S: ClipboardSink>(sink: &mut S, bytes: &[u8]) -> Result<(), String> {
    if bytes.is_empty() {
        return Err(format!("image size {} is out of range", bytes.len()));
    }
    if bytes.get(..PNG_SIGNATURE.len()) != Some(&PNG_SIGNATURE[..]) {
        return Err("the image is not a png".to_owned());
    }
    let decoded = image::load_from_memory_with_format(bytes, image::ImageFormat::Png)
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

    const PNG_1X1: &[u8] = &[
        0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f,
        0x15, 0xc4, 0x89, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x78, 0xda, 0x63, 0xfc,
        0xcf, 0xc0, 0x50, 0x0f, 0x00, 0x04, 0x85, 0x01, 0x80, 0x84, 0xa9, 0x8c, 0x21, 0x00, 0x00,
        0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
    ];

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

    fn frame(payload: &[u8]) -> Vec<u8> {
        let mut input = Vec::with_capacity(FRAME_HEADER_BYTES + payload.len());
        input.extend_from_slice(&(payload.len() as u32).to_be_bytes());
        input.extend_from_slice(payload);
        input
    }

    fn run(payloads: &[&[u8]]) -> (FakeSink, String) {
        let mut input = Vec::new();
        for payload in payloads {
            input.extend_from_slice(&frame(payload));
        }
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
    fn several_frames_are_handled_in_order() {
        const NOT_A_PNG: &[u8] = b"not a png";
        let (sink, output) = run(&[PNG_1X1, NOT_A_PNG, PNG_1X1]);
        assert_eq!(sink.images.len(), 2);
        let lines: Vec<&str> = output.lines().collect();
        assert_eq!(lines.len(), 4);
        assert_eq!(lines[0], "ready");
        assert_eq!(lines[1], "ok");
        assert_eq!(lines[2], "err the image is not a png");
        assert_eq!(lines[3], "ok");
    }

    #[test]
    fn a_non_png_payload_is_rejected() {
        const NOT_A_PNG: &[u8] = b"hello world";
        let (sink, output) = run(&[NOT_A_PNG]);
        assert!(sink.images.is_empty());
        assert_eq!(output.lines().nth(1), Some("err the image is not a png"));
    }

    #[test]
    fn an_empty_frame_is_rejected_and_reading_continues() {
        let empty: &[u8] = &[];
        let (sink, output) = run(&[empty, PNG_1X1]);
        assert_eq!(sink.images.len(), 1);
        let lines: Vec<&str> = output.lines().collect();
        assert_eq!(lines[1], "err image size 0 is out of range");
        assert_eq!(lines[2], "ok");
    }

    #[test]
    fn an_oversized_frame_is_rejected_before_reading_its_payload() {
        struct HeaderOnly {
            header: [u8; FRAME_HEADER_BYTES],
            sent: bool,
        }

        impl Read for HeaderOnly {
            fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
                assert!(!self.sent, "the oversized payload must not be read");
                buf[..FRAME_HEADER_BYTES].copy_from_slice(&self.header);
                self.sent = true;
                Ok(FRAME_HEADER_BYTES)
            }
        }

        let mut reader = HeaderOnly {
            header: ((MAX_IMAGE_BYTES + 1) as u32).to_be_bytes(),
            sent: false,
        };
        let mut output = Vec::new();
        let error = serve(&mut reader, &mut output, FakeSink::default())
            .expect_err("oversized frame must fail");
        assert_eq!(error.kind(), ErrorKind::InvalidData);
        assert_eq!(String::from_utf8(output).unwrap(), "ready\n");
    }

    #[test]
    fn a_truncated_frame_header_is_an_error() {
        let mut output = Vec::new();
        let error = serve(Cursor::new(vec![0u8, 1]), &mut output, FakeSink::default())
            .expect_err("truncated header must fail");
        assert_eq!(error.kind(), ErrorKind::UnexpectedEof);
    }

    #[test]
    fn a_truncated_frame_payload_is_an_error() {
        let mut input = 4u32.to_be_bytes().to_vec();
        input.extend_from_slice(&[0, 1]);
        let mut output = Vec::new();
        let error = serve(Cursor::new(input), &mut output, FakeSink::default())
            .expect_err("truncated payload must fail");
        assert_eq!(error.kind(), ErrorKind::UnexpectedEof);
        assert!(error.to_string().contains("truncated frame payload"));
    }

    #[test]
    fn a_broken_sink_reports_the_error_and_keeps_reading() {
        struct Broken;
        impl ClipboardSink for Broken {
            fn set_image(&mut self, _: ImageData<'_>) -> Result<(), String> {
                Err("clipboard is busy".to_owned())
            }
        }
        let mut output = Vec::new();
        serve(Cursor::new(frame(PNG_1X1)), &mut output, Broken).unwrap();
        let output = String::from_utf8(output).unwrap();
        assert_eq!(output.lines().nth(1), Some("err clipboard is busy"));
    }
}
