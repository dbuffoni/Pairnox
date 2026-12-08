//! Reading and writing a text file without changing what the user did not
//! touch: the encoding, the byte order mark, the line endings and a missing
//! final newline all come back exactly as they were.
//!
//! Supported: UTF-8 (with or without a byte order mark), UTF-16 with a byte
//! order mark (little or big endian) and Latin-1 (ISO 8859-1) for files that
//! are not valid UTF-8. Anything with NUL bytes that is not UTF-16 is binary
//! and is never edited.

/// How the bytes of a file are turned into characters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Encoding {
    /// UTF-8 without a byte order mark.
    Utf8,
    /// UTF-8 with a byte order mark.
    Utf8Bom,
    /// UTF-16, little endian, with a byte order mark.
    Utf16Le,
    /// UTF-16, big endian, with a byte order mark.
    Utf16Be,
    /// ISO 8859-1: every byte is the character of the same number.
    Latin1,
}

impl Encoding {
    /// The name shown in the footer.
    pub fn name(self) -> &'static str {
        match self {
            Encoding::Utf8 => "UTF-8",
            Encoding::Utf8Bom => "UTF-8 BOM",
            Encoding::Utf16Le => "UTF-16 LE",
            Encoding::Utf16Be => "UTF-16 BE",
            Encoding::Latin1 => "Latin-1",
        }
    }
}

/// How lines end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineEnding {
    /// `\n`.
    Lf,
    /// `\r\n`.
    Crlf,
    /// `\r` (old Mac files).
    Cr,
}

impl LineEnding {
    /// The characters of the ending.
    pub fn text(self) -> &'static str {
        match self {
            LineEnding::Lf => "\n",
            LineEnding::Crlf => "\r\n",
            LineEnding::Cr => "\r",
        }
    }

    /// The name shown in the footer.
    pub fn name(self) -> &'static str {
        match self {
            LineEnding::Lf => "LF",
            LineEnding::Crlf => "CRLF",
            LineEnding::Cr => "CR",
        }
    }
}

/// A file read for editing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decoded {
    /// The lines, without their endings (at least one, maybe empty).
    pub lines: Vec<String>,
    /// How the bytes were read.
    pub encoding: Encoding,
    /// The line ending that was found (the most used one when mixed).
    pub ending: LineEnding,
    /// More than one kind of line ending was found: saving writes `ending`
    /// everywhere.
    pub mixed: bool,
    /// The last line ends with a line ending.
    pub final_newline: bool,
}

/// Why a file cannot be edited.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CodecError {
    /// The bytes are not text (NUL bytes without a UTF-16 mark).
    Binary,
    /// A UTF-16 file with an odd number of bytes or a broken pair.
    BrokenUtf16,
}

impl std::fmt::Display for CodecError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CodecError::Binary => f.write_str("binary file: it is shown as hex, not edited"),
            CodecError::BrokenUtf16 => f.write_str("broken UTF-16 text: not edited"),
        }
    }
}

/// Reads `bytes` as text.
pub fn decode(bytes: &[u8]) -> Result<Decoded, CodecError> {
    let (encoding, text) = if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        match std::str::from_utf8(rest) {
            Ok(s) => (Encoding::Utf8Bom, s.to_owned()),
            Err(_) => return Err(CodecError::Binary),
        }
    } else if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        (Encoding::Utf16Le, utf16(rest, u16::from_le_bytes)?)
    } else if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        (Encoding::Utf16Be, utf16(rest, u16::from_be_bytes)?)
    } else if bytes.contains(&0) {
        return Err(CodecError::Binary);
    } else if let Ok(s) = std::str::from_utf8(bytes) {
        (Encoding::Utf8, s.to_owned())
    } else {
        (Encoding::Latin1, bytes.iter().map(|b| char::from(*b)).collect())
    };
    let (lines, ending, mixed, final_newline) = split_lines(&text);
    Ok(Decoded { lines, encoding, ending, mixed, final_newline })
}

fn utf16(bytes: &[u8], read: fn([u8; 2]) -> u16) -> Result<String, CodecError> {
    if !bytes.len().is_multiple_of(2) {
        return Err(CodecError::BrokenUtf16);
    }
    let units: Vec<u16> = bytes.chunks_exact(2).map(|p| read([p[0], p[1]])).collect();
    String::from_utf16(&units).map_err(|_| CodecError::BrokenUtf16)
}

/// Cuts `text` into lines; also says the ending, whether endings are mixed
/// and whether the text ends with one.
fn split_lines(text: &str) -> (Vec<String>, LineEnding, bool, bool) {
    let mut lines = Vec::new();
    let mut line = String::new();
    let (mut lf, mut crlf, mut cr) = (0usize, 0usize, 0usize);
    let mut chars = text.chars().peekable();
    let mut ends_with_ending = false;
    while let Some(c) = chars.next() {
        match c {
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                    crlf += 1;
                } else {
                    cr += 1;
                }
                lines.push(std::mem::take(&mut line));
                ends_with_ending = true;
            }
            '\n' => {
                lf += 1;
                lines.push(std::mem::take(&mut line));
                ends_with_ending = true;
            }
            _ => {
                line.push(c);
                ends_with_ending = false;
            }
        }
    }
    // A text that ends with a line ending has no last partial line: the
    // editor shows an empty last line only for an empty file.
    if !ends_with_ending || lines.is_empty() {
        lines.push(line);
    }
    let kinds = usize::from(lf > 0) + usize::from(crlf > 0) + usize::from(cr > 0);
    let ending = if crlf >= lf && crlf >= cr && crlf > 0 {
        LineEnding::Crlf
    } else if cr > lf {
        LineEnding::Cr
    } else {
        LineEnding::Lf
    };
    (lines, ending, kinds > 1, ends_with_ending)
}

/// Why text cannot be written in its encoding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unencodable(pub char);

impl std::fmt::Display for Unencodable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "'{}' cannot be saved in this encoding (Latin-1)", self.0)
    }
}

/// Turns lines back into the bytes of a file.
pub fn encode(
    lines: &[String],
    encoding: Encoding,
    ending: LineEnding,
    final_newline: bool,
) -> Result<Vec<u8>, Unencodable> {
    let mut text = lines.join(ending.text());
    if final_newline {
        text.push_str(ending.text());
    }
    Ok(match encoding {
        Encoding::Utf8 => text.into_bytes(),
        Encoding::Utf8Bom => {
            let mut out = vec![0xEF, 0xBB, 0xBF];
            out.extend_from_slice(text.as_bytes());
            out
        }
        Encoding::Utf16Le => {
            let mut out = vec![0xFF, 0xFE];
            out.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
            out
        }
        Encoding::Utf16Be => {
            let mut out = vec![0xFE, 0xFF];
            out.extend(text.encode_utf16().flat_map(u16::to_be_bytes));
            out
        }
        Encoding::Latin1 => {
            let mut out = Vec::with_capacity(text.len());
            for c in text.chars() {
                out.push(u8::try_from(u32::from(c)).map_err(|_| Unencodable(c))?);
            }
            out
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round_trip(bytes: &[u8]) {
        let d = decode(bytes).unwrap();
        let back = encode(&d.lines, d.encoding, d.ending, d.final_newline).unwrap();
        if !d.mixed {
            assert_eq!(back, bytes, "{d:?}");
        }
    }

    #[test]
    fn plain_files_come_back_byte_for_byte() {
        for bytes in [
            &b""[..],
            b"one",
            b"one\n",
            b"one\ntwo",
            b"one\r\ntwo\r\n",
            b"one\rtwo\r",
            b"\n\n",
            "caf\u{e9} \u{1F600}\n".as_bytes(),
            b"\xEF\xBB\xBFbom\n",
            b"\xFF\xFEa\0\n\0",
            b"\xFE\xFF\0a\0\n",
            b"caf\xE9\n",
        ] {
            round_trip(bytes);
        }
    }

    #[test]
    fn the_encoding_ending_and_final_newline_are_found() {
        let d = decode(b"a\r\nb").unwrap();
        assert_eq!(
            (d.lines.clone(), d.ending, d.final_newline, d.mixed),
            (vec!["a".to_owned(), "b".to_owned()], LineEnding::Crlf, false, false)
        );
        assert_eq!(decode(b"caf\xE9").unwrap().encoding, Encoding::Latin1);
        assert_eq!(decode(b"\xEF\xBB\xBFx").unwrap().encoding, Encoding::Utf8Bom);
        assert_eq!(decode("é".as_bytes()).unwrap().encoding, Encoding::Utf8);
        assert_eq!(decode(b"").unwrap().lines, [String::new()]);
        assert_eq!(decode(b"\n").unwrap().lines, [String::new()], "one empty line, with an ending");
    }

    #[test]
    fn mixed_endings_are_reported_and_unified_to_the_most_used() {
        let d = decode(b"a\r\nb\r\nc\nd").unwrap();
        assert!(d.mixed);
        assert_eq!(d.ending, LineEnding::Crlf);
        let back = encode(&d.lines, d.encoding, d.ending, d.final_newline).unwrap();
        assert_eq!(back, b"a\r\nb\r\nc\r\nd");
    }

    #[test]
    fn binary_and_broken_files_are_refused() {
        assert_eq!(decode(b"a\0b"), Err(CodecError::Binary));
        assert_eq!(decode(b"\xFF\xFEa"), Err(CodecError::BrokenUtf16));
        assert_eq!(decode(b"\xFF\xFE\x00\xD8"), Err(CodecError::BrokenUtf16), "lone surrogate");
    }

    #[test]
    fn latin1_refuses_what_it_cannot_hold() {
        let lines = vec!["\u{20AC}".to_owned()];
        assert_eq!(
            encode(&lines, Encoding::Latin1, LineEnding::Lf, false),
            Err(Unencodable('\u{20AC}'))
        );
        assert_eq!(
            encode(&["\u{e9}".to_owned()], Encoding::Latin1, LineEnding::Lf, false).unwrap(),
            b"\xE9"
        );
    }
}
