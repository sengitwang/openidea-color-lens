//! Color Lens — inline color previews outside style sheets.
//!
//! OpenIDEA already previews `#hex`, `rgb()`/`hsl()` and CSS names in CSS/HTML/XML
//! style sheets and markup. This plugin covers the gap: colour literals in code
//! and configuration files that the built-in scanner deliberately skips:
//!
//! * bare `#rgb` / `#rgba` / `#rrggbb` / `#rrggbbaa` in code (quoted hex is
//!   already handled by the built-in scanner, so quoted literals are ignored);
//! * `0xRRGGBB` / `0xRRGGBBAA` numeric literals;
//! * `Color.RED`-style named constants (`Color`, `Colors`, `UIColor`, `NSColor`).
//!
//! It exports only the `colors` / `color-presentations` language features, so it
//! requests no capabilities and never touches the filesystem or the network.

mod colors_data;

use openidea_plugin::language_features::{ColorInfo, Document, LanguageFeatures};
use openidea_plugin::text::position;
use openidea_plugin::{Error, Invocation, Plugin, Range};

#[derive(Default)]
pub struct ColorLens;

/// Languages handled by this plugin. Style sheets / markup are excluded on
/// purpose: the IDE's built-in colour preview already covers them.
const SUPPORTED: &[&str] = &[
    "javascript",
    "javascriptreact",
    "typescript",
    "typescriptreact",
    "java",
    "kotlin",
    "scala",
    "groovy",
    "go",
    "c",
    "cpp",
    "csharp",
    "swift",
    "objective-c",
    "objective-cpp",
    "php",
    "dart",
    "rust",
    "ruby",
    "python",
    "r",
    "sql",
    "json",
    "jsonc",
    "yaml",
    "toml",
    "properties",
    "ini",
    "graphql",
    "proto",
    "http",
];

/// Languages where a leading `#` starts a line comment, so a bare `#hex` is
/// never a colour (the built-in scanner handles quoted hex there).
const HASH_COMMENT: &[&str] = &[
    "python", "ruby", "r", "yaml", "toml", "ini", "properties", "shellscript", "powershell",
    "perl", "elixir", "julia", "makefile", "dockerfile", "dotenv", "ignore", "git-commit",
];

/// Languages using `--` line comments.
const DASH_COMMENT: &[&str] = &["sql", "lua", "haskell"];

/// Languages where `0xRRGGBB` is idiomatic as a colour literal.
const HEX_LANGUAGES: &[&str] = &[
    "java", "kotlin", "scala", "groovy", "c", "cpp", "csharp", "swift", "dart", "go", "php",
    "javascript", "typescript", "javascriptreact", "typescriptreact", "rust",
];

const PREFIXES: &[&str] = &["Color", "Colors", "UIColor", "NSColor"];

#[derive(Clone, Copy, Debug, PartialEq)]
struct Found {
    start: usize,
    end: usize,
    r: u8,
    g: u8,
    b: u8,
    a: f32,
}

fn is_ident(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_' || c == b'$'
}

fn boundary(bytes: &[u8], start: usize, end: usize) -> bool {
    (start == 0 || !is_ident(bytes[start - 1])) && (end >= bytes.len() || !is_ident(bytes[end]))
}

fn hex_digit(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        b'A'..=b'F' => Some(c - b'A' + 10),
        _ => None,
    }
}

fn hex_value(bytes: &[u8], start: usize, len: usize) -> u32 {
    let mut v = 0u32;
    for &c in &bytes[start..start + len] {
        v = (v << 4) | u32::from(hex_digit(c).unwrap_or(0));
    }
    v
}

fn skip_line(bytes: &[u8], mut i: usize) -> usize {
    while i < bytes.len() && bytes[i] != b'\n' {
        i += 1;
    }
    i
}

fn skip_string(bytes: &[u8], mut i: usize, quote: u8) -> usize {
    let start = i;
    i += 1;
    while i < bytes.len() {
        if bytes[i] == b'\\' && quote != b'`' {
            i += 2;
            continue;
        }
        if bytes[i] == quote {
            return i + 1;
        }
        i += 1;
    }
    start.max(bytes.len())
}

fn parse_hash(bytes: &[u8], i: usize) -> Option<Found> {
    for len in [8usize, 6, 4, 3] {
        let end = i + 1 + len;
        if end > bytes.len() || !bytes[i + 1..end].iter().all(|c| c.is_ascii_hexdigit()) {
            continue;
        }
        if !boundary(bytes, i, end) {
            continue;
        }
        let (r, g, b, a) = match len {
            3 => {
                let v = hex_value(bytes, i + 1, 3);
                (
                    (((v >> 8) & 0xf) as u8) * 17,
                    (((v >> 4) & 0xf) as u8) * 17,
                    (v & 0xf) as u8 * 17,
                    1.0,
                )
            }
            4 => {
                let v = hex_value(bytes, i + 1, 4);
                (
                    (((v >> 12) & 0xf) as u8) * 17,
                    (((v >> 8) & 0xf) as u8) * 17,
                    (((v >> 4) & 0xf) as u8) * 17,
                    ((v & 0xf) as f32) / 15.0,
                )
            }
            6 => {
                let v = hex_value(bytes, i + 1, 6);
                (
                    ((v >> 16) & 0xff) as u8,
                    ((v >> 8) & 0xff) as u8,
                    (v & 0xff) as u8,
                    1.0,
                )
            }
            _ => {
                let v = hex_value(bytes, i + 1, 8);
                (
                    ((v >> 24) & 0xff) as u8,
                    ((v >> 16) & 0xff) as u8,
                    ((v >> 8) & 0xff) as u8,
                    (v & 0xff) as f32 / 255.0,
                )
            }
        };
        return Some(Found {
            start: i,
            end,
            r,
            g,
            b,
            a,
        });
    }
    None
}

fn parse_0x(bytes: &[u8], i: usize) -> Option<Found> {
    for len in [8usize, 6] {
        let start = i + 2;
        let end = start + len;
        if end > bytes.len() || !bytes[start..end].iter().all(|c| c.is_ascii_hexdigit()) {
            continue;
        }
        if !boundary(bytes, i, end) {
            continue;
        }
        let v = hex_value(bytes, start, len);
        let (r, g, b, a) = if len == 8 {
            (
                ((v >> 24) & 0xff) as u8,
                ((v >> 16) & 0xff) as u8,
                ((v >> 8) & 0xff) as u8,
                (v & 0xff) as f32 / 255.0,
            )
        } else {
            (
                ((v >> 16) & 0xff) as u8,
                ((v >> 8) & 0xff) as u8,
                (v & 0xff) as u8,
                1.0,
            )
        };
        return Some(Found {
            start: i,
            end,
            r,
            g,
            b,
            a,
        });
    }
    None
}

fn named_rgb(name: &[u8]) -> Option<(u8, u8, u8)> {
    colors_data::NAMED
        .iter()
        .find(|(candidate, _, _, _)| candidate.as_bytes().eq_ignore_ascii_case(name))
        .map(|(_, r, g, b)| (*r, *g, *b))
}

fn parse_named(text: &str, bytes: &[u8], i: usize) -> Option<Found> {
    for prefix in PREFIXES {
        if !text[i..].starts_with(prefix) {
            continue;
        }
        let dot = i + prefix.len();
        if dot >= bytes.len() || bytes[dot] != b'.' {
            continue;
        }
        let name_start = dot + 1;
        if name_start >= bytes.len() || !bytes[name_start].is_ascii_alphabetic() {
            continue;
        }
        let mut end = name_start;
        while end < bytes.len() && bytes[end].is_ascii_alphabetic() {
            end += 1;
        }
        if !boundary(bytes, i, end) {
            continue;
        }
        if let Some((r, g, b)) = named_rgb(&bytes[name_start..end]) {
            return Some(Found {
                start: i,
                end,
                r,
                g,
                b,
                a: 1.0,
            });
        }
    }
    None
}

/// Scan a document for supported colour literals. All pattern bytes are ASCII,
/// and slicing only happens at ASCII positions, so multi-byte UTF-8 text is safe.
fn scan(text: &str, language: &str) -> Vec<Found> {
    let bytes = text.as_bytes();
    let hash_comments = HASH_COMMENT.contains(&language);
    let dash_comments = DASH_COMMENT.contains(&language);
    let allow_0x = HEX_LANGUAGES.contains(&language);
    let mut out = Vec::new();
    let mut i = 0;
    let mut block_comment = false;

    while i < bytes.len() {
        let c = bytes[i];
        if block_comment {
            if c == b'*' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
                block_comment = false;
                i += 2;
            } else {
                i += 1;
            }
            continue;
        }
        if !c.is_ascii() {
            i += 1;
            continue;
        }
        if hash_comments && c == b'#' {
            i = skip_line(bytes, i);
            continue;
        }
        if c == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            i = skip_line(bytes, i);
            continue;
        }
        if c == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
            block_comment = true;
            i += 2;
            continue;
        }
        if dash_comments && c == b'-' && i + 1 < bytes.len() && bytes[i + 1] == b'-' {
            i = skip_line(bytes, i);
            continue;
        }
        if c == b'"' || c == b'\'' || c == b'`' {
            i = skip_string(bytes, i, c);
            continue;
        }
        let found = if c == b'#' {
            parse_hash(bytes, i)
        } else if allow_0x && c == b'0' && i + 1 < bytes.len() && (bytes[i + 1] == b'x' || bytes[i + 1] == b'X') {
            parse_0x(bytes, i)
        } else if c.is_ascii_alphabetic() {
            parse_named(text, bytes, i)
        } else {
            None
        };
        if let Some(f) = found {
            out.push(f);
            i = f.end;
            continue;
        }
        i += 1;
    }
    out
}

fn byte(value: f32) -> u8 {
    (value * 255.0).round().clamp(0.0, 255.0) as u8
}

/// RGB (0..255) to HSL (h in degrees, s/l in percent).
fn rgb_to_hsl(r: u8, g: u8, b: u8) -> (u32, u32, u32) {
    let r = f64::from(r) / 255.0;
    let g = f64::from(g) / 255.0;
    let b = f64::from(b) / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) / 2.0;
    let d = max - min;
    if d == 0.0 {
        return (0, 0, (l * 100.0).round() as u32);
    }
    let s = d / (1.0 - (2.0 * l - 1.0).abs());
    let h = if max == r {
        ((g - b) / d) % 6.0
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    let h = (h * 60.0).round() as i32;
    let h = if h < 0 { h + 360 } else { h };
    (h as u32, (s * 100.0).round() as u32, (l * 100.0).round() as u32)
}

impl LanguageFeatures for ColorLens {
    fn colors(&mut self, doc: &Document) -> Vec<ColorInfo> {
        if !SUPPORTED.contains(&doc.language.as_str()) {
            return Vec::new();
        }
        scan(&doc.text, &doc.language)
            .into_iter()
            .map(|f| ColorInfo {
                range: Range::new(position(&doc.text, f.start), position(&doc.text, f.end)),
                red: f32::from(f.r) / 255.0,
                green: f32::from(f.g) / 255.0,
                blue: f32::from(f.b) / 255.0,
                alpha: f.a,
            })
            .collect()
    }

    fn color_presentations(&mut self, doc: &Document, color: ColorInfo) -> Vec<String> {
        let (r, g, b) = (byte(color.red), byte(color.green), byte(color.blue));
        let alpha = color.alpha.clamp(0.0, 1.0);
        let hex = format!("#{r:02x}{g:02x}{b:02x}");
        let mut out = vec![hex.clone()];
        if HEX_LANGUAGES.contains(&doc.language.as_str()) {
            out.push(format!("0x{r:02X}{g:02X}{b:02X}"));
        }
        out.push(format!("rgb({r}, {g}, {b})"));
        let (h, s, l) = rgb_to_hsl(r, g, b);
        out.push(format!("hsl({h}, {s}%, {l}%)"));
        if alpha < 0.999 {
            let a = byte(alpha);
            out.push(format!("{hex}{a:02x}"));
            out.push(format!("rgba({r}, {g}, {b}, {alpha:.2})"));
        }
        out
    }
}

impl Plugin for ColorLens {
    fn run_command(&mut self, id: &str, _ctx: &Invocation, _arg: Option<&str>) -> Result<Option<String>, Error> {
        Err(Error::NotFound(format!("unknown command {id}")))
    }
}

openidea_plugin::register_plugin!(ColorLens, language_features);

#[cfg(test)]
mod tests {
    use super::*;

    fn doc(language: &str, text: &str) -> Document {
        Document {
            path: format!("test.{language}"),
            language: language.to_string(),
            version: 1,
            text: text.to_string(),
        }
    }

    fn colors(language: &str, text: &str) -> Vec<ColorInfo> {
        ColorLens.colors(&doc(language, text))
    }

    fn rgba(c: &ColorInfo) -> (u8, u8, u8, u8) {
        (
            byte(c.red),
            byte(c.green),
            byte(c.blue),
            byte(c.alpha),
        )
    }

    #[test]
    fn bare_hex_lengths_and_alpha() {
        let text = "const a = #f00; const b = #abcd; const c = #336699; const d = #11223344;";
        let got = colors("javascript", text);
        assert_eq!(got.len(), 4);
        assert_eq!(rgba(&got[0]), (255, 0, 0, 255));
        assert_eq!(rgba(&got[1]), (170, 187, 204, 221));
        assert_eq!(rgba(&got[2]), (51, 102, 153, 255));
        assert_eq!(rgba(&got[3]), (17, 34, 51, 68));
    }

    #[test]
    fn hex_0x_literals() {
        let got = colors("java", "int red = 0xff0000; int half = 0x00000080;");
        assert_eq!(got.len(), 2);
        assert_eq!(rgba(&got[0]), (255, 0, 0, 255));
        assert_eq!(rgba(&got[1]), (0, 0, 0, 128));
    }

    #[test]
    fn named_color_constants() {
        let got = colors("swift", "let a = UIColor.KHAKI; let b = Color.rebeccapurple; let c = color.red;");
        assert_eq!(got.len(), 2);
        assert_eq!(rgba(&got[0]), (240, 230, 140, 255));
        assert_eq!(rgba(&got[1]), (102, 51, 153, 255));
    }

    #[test]
    fn skips_comments_strings_and_builtin_languages() {
        let text = "// #ff0000\n/* Color.RED */\nconst s = \"#00ff00\";\nColor.BLUE";
        let got = colors("javascript", text);
        assert_eq!(got.len(), 1);
        assert_eq!(rgba(&got[0]), (0, 0, 255, 255));
        assert!(colors("css", "a { color: #ff0000 }").is_empty());
        assert!(colors("python", "#ff0000").is_empty());
        assert!(colors("markdown", "#ff0000").is_empty());
    }

    #[test]
    fn block_comment_spanning_lines() {
        let text = "/* start\n#ffffff\nend */\n#000000";
        let got = colors("go", text);
        assert_eq!(got.len(), 1);
        assert_eq!(rgba(&got[0]), (0, 0, 0, 255));
    }

    #[test]
    fn utf8_positions_are_utf16_columns() {
        let text = "let s = \"烫\"; #abc";
        let got = colors("javascript", text);
        assert_eq!(got.len(), 1);
        // `烫` is one UTF-16 unit, so the colour starts at column 13.
        assert_eq!(got[0].range.start.line, 0);
        assert_eq!(got[0].range.start.character, 13);
        assert_eq!(got[0].range.end.character, 17);
    }

    #[test]
    fn presentation_formats() {
        let c = ColorInfo {
            range: Range::default(),
            red: 1.0,
            green: 0.0,
            blue: 0.0,
            alpha: 1.0,
        };
        let got = ColorLens.color_presentations(&doc("javascript", ""), c.clone());
        assert_eq!(got[0], "#ff0000");
        assert!(got.contains(&"rgb(255, 0, 0)".to_string()));
        assert!(got.contains(&"hsl(0, 100%, 50%)".to_string()));
        assert!(!got.iter().any(|s| s.starts_with("rgba(")));

        let half = ColorInfo { alpha: 0.5, ..c };
        let got = ColorLens.color_presentations(&doc("java", ""), half);
        assert!(got.contains(&"0xFF0000".to_string()));
        assert!(got.contains(&"#ff000080".to_string()), "got: {got:?}");
        assert!(got.iter().any(|s| s.starts_with("rgba(")));
    }

    #[test]
    fn manifest_declares_every_supported_language() {
        let manifest = include_str!("../plugin.toml");
        assert!(manifest.contains("kinds = [\"colors\"]"));
        for lang in SUPPORTED {
            assert!(
                manifest.contains(&format!("\"{lang}\"")),
                "manifest is missing language {lang}"
            );
        }
    }

    #[test]
    fn no_partial_or_invalid_matches() {
        assert!(colors("javascript", "#ff").is_empty());
        assert!(colors("javascript", "#fffffff").is_empty());
        assert!(colors("javascript", "a#ff0000").is_empty());
        assert!(colors("javascript", "Color.NOTACOLOR").is_empty());
        assert!(colors("python", "0xff0000").is_empty());
    }
}
