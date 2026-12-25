use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum TextEncoding {
    #[default]
    Utf8,
    Utf8Bom,
    Utf16Le,
    Utf16Be,
}

impl TextEncoding {
    pub const ALL: [TextEncoding; 4] = [
        TextEncoding::Utf8,
        TextEncoding::Utf8Bom,
        TextEncoding::Utf16Le,
        TextEncoding::Utf16Be,
    ];

    pub fn label(self) -> &'static str {
        match self {
            TextEncoding::Utf8 => "UTF-8",
            TextEncoding::Utf8Bom => "UTF-8 with BOM",
            TextEncoding::Utf16Le => "UTF-16 LE",
            TextEncoding::Utf16Be => "UTF-16 BE",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            TextEncoding::Utf8 => "UTF-8",
            TextEncoding::Utf8Bom => "UTF-8 BOM",
            TextEncoding::Utf16Le => "UTF-16 LE",
            TextEncoding::Utf16Be => "UTF-16 BE",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum LineEnding {
    #[default]
    CrLf,
    Lf,
}

impl LineEnding {
    pub fn short_label(self) -> &'static str {
        match self {
            LineEnding::CrLf => "CRLF",
            LineEnding::Lf => "LF",
        }
    }

    pub fn toggled(self) -> Self {
        match self {
            LineEnding::CrLf => LineEnding::Lf,
            LineEnding::Lf => LineEnding::CrLf,
        }
    }
}

fn detect_line_ending(text: &str) -> LineEnding {
    let bytes = text.as_bytes();
    let mut crlf_count = 0usize;
    let mut lf_count = 0usize;
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\r' && i + 1 < bytes.len() && bytes[i + 1] == b'\n' {
            crlf_count += 1;
            i += 2;
        } else if bytes[i] == b'\n' {
            lf_count += 1;
            i += 1;
        } else {
            i += 1;
        }
    }

    if crlf_count == 0 && lf_count == 0 {
        LineEnding::CrLf
    } else if lf_count > crlf_count {
        LineEnding::Lf
    } else {
        LineEnding::CrLf
    }
}

fn looks_like_utf16_no_bom(bytes: &[u8]) -> Option<TextEncoding> {
    if bytes.len() < 4 || bytes.len() % 2 != 0 {
        return None;
    }
    let pairs = bytes.len() / 2;
    let mut even_zero = 0usize;
    let mut odd_zero = 0usize;
    for chunk in bytes.chunks_exact(2) {
        if chunk[0] == 0 {
            even_zero += 1;
        }
        if chunk[1] == 0 {
            odd_zero += 1;
        }
    }
    if odd_zero * 4 > pairs && even_zero * 20 < pairs {
        Some(TextEncoding::Utf16Le)
    } else if even_zero * 4 > pairs && odd_zero * 20 < pairs {
        Some(TextEncoding::Utf16Be)
    } else {
        None
    }
}

fn decode_utf16(bytes: &[u8], little_endian: bool) -> String {
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|c| {
            if little_endian {
                u16::from_le_bytes([c[0], c[1]])
            } else {
                u16::from_be_bytes([c[0], c[1]])
            }
        })
        .collect();
    String::from_utf16_lossy(&units)
}

/// Decodes raw file bytes into internal `\n`-normalized text along with the
/// detected `TextEncoding` and `LineEnding`.
pub fn decode_bytes(bytes: &[u8]) -> (String, TextEncoding, LineEnding) {
    let (raw_text, encoding) = if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        let rest = &bytes[3..];
        let text = match std::str::from_utf8(rest) {
            Ok(s) => s.to_owned(),
            Err(_) => String::from_utf8_lossy(rest).into_owned(),
        };
        (text, TextEncoding::Utf8Bom)
    } else if bytes.starts_with(&[0xFF, 0xFE]) {
        (decode_utf16(&bytes[2..], true), TextEncoding::Utf16Le)
    } else if bytes.starts_with(&[0xFE, 0xFF]) {
        (decode_utf16(&bytes[2..], false), TextEncoding::Utf16Be)
    } else if let Ok(s) = std::str::from_utf8(bytes) {
        if let Some(u16_enc) = looks_like_utf16_no_bom(bytes) {
            let le = u16_enc == TextEncoding::Utf16Le;
            (decode_utf16(bytes, le), u16_enc)
        } else {
            (s.to_owned(), TextEncoding::Utf8)
        }
    } else if let Some(u16_enc) = looks_like_utf16_no_bom(bytes) {
        let le = u16_enc == TextEncoding::Utf16Le;
        (decode_utf16(bytes, le), u16_enc)
    } else {
        // Graceful fallback for legacy Windows ANSI (Windows-1252) files
        let (cow, _, _) = encoding_rs::WINDOWS_1252.decode(bytes);
        (cow.into_owned(), TextEncoding::Utf8)
    };

    let line_ending = detect_line_ending(&raw_text);
    let normalized = raw_text.replace("\r\n", "\n").replace('\r', "\n");
    (normalized, encoding, line_ending)
}

/// Encodes internal `\n`-normalized text using the requested `TextEncoding`
/// and `LineEnding`, emitting BOM bytes where appropriate.
pub fn encode_text(text: &str, encoding: TextEncoding, line_ending: LineEnding) -> Vec<u8> {
    let converted: String = match line_ending {
        LineEnding::Lf => text.replace("\r\n", "\n").replace('\r', "\n"),
        LineEnding::CrLf => text.replace("\r\n", "\n").replace('\r', "\n").replace('\n', "\r\n"),
    };

    match encoding {
        TextEncoding::Utf8 => converted.into_bytes(),
        TextEncoding::Utf8Bom => {
            let mut out = Vec::with_capacity(3 + converted.len());
            out.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
            out.extend_from_slice(converted.as_bytes());
            out
        }
        TextEncoding::Utf16Le => {
            let mut out = Vec::with_capacity(2 + converted.len() * 2);
            out.extend_from_slice(&[0xFF, 0xFE]);
            for unit in converted.encode_utf16() {
                out.extend_from_slice(&unit.to_le_bytes());
            }
            out
        }
        TextEncoding::Utf16Be => {
            let mut out = Vec::with_capacity(2 + converted.len() * 2);
            out.extend_from_slice(&[0xFE, 0xFF]);
            for unit in converted.encode_utf16() {
                out.extend_from_slice(&unit.to_be_bytes());
            }
            out
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "Hello, world!\n世界 こんにちは 안녕하세요\nEmoji: 🚀✨";

    #[test]
    fn roundtrip_all_encodings_crlf_and_lf() {
        for enc in TextEncoding::ALL {
            for eol in [LineEnding::CrLf, LineEnding::Lf] {
                let bytes = encode_text(SAMPLE, enc, eol);
                let (decoded, det_enc, det_eol) = decode_bytes(&bytes);
                assert_eq!(decoded, SAMPLE, "text mismatch for {enc:?} / {eol:?}");
                assert_eq!(det_enc, enc, "encoding mismatch for {enc:?}");
                assert_eq!(det_eol, eol, "line ending mismatch for {enc:?} / {eol:?}");
            }
        }
    }

    #[test]
    fn empty_file_defaults() {
        let (decoded, enc, eol) = decode_bytes(&[]);
        assert_eq!(decoded, "");
        assert_eq!(enc, TextEncoding::Utf8);
        assert_eq!(eol, LineEnding::CrLf);
    }

    #[test]
    fn bom_prefixes_are_emitted_correctly() {
        assert!(encode_text("abc", TextEncoding::Utf8Bom, LineEnding::Lf)
            .starts_with(&[0xEF, 0xBB, 0xBF, b'a']));
        assert!(encode_text("abc", TextEncoding::Utf16Le, LineEnding::Lf)
            .starts_with(&[0xFF, 0xFE, b'a', 0x00]));
        assert!(encode_text("abc", TextEncoding::Utf16Be, LineEnding::Lf)
            .starts_with(&[0xFE, 0xFF, 0x00, b'a']));
    }

    #[test]
    fn invalid_utf8_falls_back_gracefully() {
        // Windows-1252 "café"
        let raw = [b'c', b'a', b'f', 0xE9];
        let (decoded, enc, _eol) = decode_bytes(&raw);
        assert_eq!(decoded, "café");
        assert_eq!(enc, TextEncoding::Utf8);
    }

    #[test]
    fn bomless_utf16_is_detected() {
        let mut le_bytes = Vec::new();
        for ch in "Hello World".encode_utf16() {
            le_bytes.extend_from_slice(&ch.to_le_bytes());
        }
        let (decoded, enc, _) = decode_bytes(&le_bytes);
        assert_eq!(decoded, "Hello World");
        assert_eq!(enc, TextEncoding::Utf16Le);
    }
}
