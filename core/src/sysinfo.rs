//! What the iPod says about itself in iPod_Control/Device/SysInfo and SysInfoExtended.

use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SysInfo {
    /// Model number as written, such as "xMB565".
    pub model_number: Option<String>,
    pub serial: Option<String>,
    /// FireWire GUID without the 0x prefix, upper case.
    pub guid: Option<String>,
    /// Codec names or ids listed under AudioCodecs in SysInfoExtended.
    pub audio_codecs: Vec<String>,
}

/// Plain `key: value` lines of SysInfo.
fn parse_sysinfo(text: &str, into: &mut SysInfo) {
    for line in text.lines() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let value = value.trim();
        if value.is_empty() {
            continue;
        }
        match key.trim() {
            "ModelNumStr" => into.model_number = Some(value.to_string()),
            "pszSerialNumber" => into.serial = Some(value.to_string()),
            "FirewireGuid" => into.guid = Some(clean_guid(value)),
            _ => {}
        }
    }
}

fn clean_guid(value: &str) -> String {
    value
        .trim()
        .trim_start_matches("0x")
        .trim_start_matches("0X")
        .to_ascii_uppercase()
}

/// A tiny reader for the XML property list of SysInfoExtended: elements in document order.
#[derive(Debug, PartialEq)]
enum Tok<'a> {
    Open(&'a str),
    Close(&'a str),
    Text(&'a str),
}

fn tokens(text: &str) -> Vec<Tok<'_>> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find('<') {
        let before = rest[..start].trim();
        if !before.is_empty() {
            out.push(Tok::Text(before));
        }
        let Some(end) = rest[start..].find('>') else {
            break;
        };
        let tag = &rest[start + 1..start + end];
        rest = &rest[start + end + 1..];
        if tag.starts_with('?') || tag.starts_with('!') {
            continue;
        }
        if let Some(name) = tag.strip_prefix('/') {
            out.push(Tok::Close(name.trim()));
        } else {
            let selfclosing = tag.ends_with('/');
            let name = tag
                .trim_end_matches('/')
                .split_whitespace()
                .next()
                .unwrap_or("");
            out.push(Tok::Open(name));
            if selfclosing {
                out.push(Tok::Close(name));
            }
        }
    }
    out
}

fn unescape(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&amp;", "&")
}

/// Top-level string values by key, plus every string and key below AudioCodecs.
fn parse_extended(text: &str, into: &mut SysInfo) {
    let toks = tokens(text);
    let mut depth = 0usize; // dict/array nesting; the top-level dict is depth 1
    let mut pending_key: Option<String> = None;
    let mut codecs_depth: Option<usize> = None;
    let mut i = 0;
    while i < toks.len() {
        match &toks[i] {
            Tok::Open("dict") | Tok::Open("array") => {
                depth += 1;
                if depth == 2 && pending_key.as_deref() == Some("AudioCodecs") {
                    codecs_depth = Some(depth);
                }
                pending_key = None;
            }
            Tok::Close("dict") | Tok::Close("array") => {
                if codecs_depth == Some(depth) {
                    codecs_depth = None;
                }
                depth = depth.saturating_sub(1);
            }
            Tok::Open("key") => {
                if let Some(Tok::Text(name)) = toks.get(i + 1) {
                    let name = unescape(name);
                    if codecs_depth.is_some() && !into.audio_codecs.contains(&name) {
                        into.audio_codecs.push(name.clone());
                    }
                    pending_key = Some(name);
                }
            }
            Tok::Open(kind @ ("string" | "integer" | "data")) => {
                if let Some(Tok::Text(value)) = toks.get(i + 1) {
                    let value = unescape(value);
                    if codecs_depth.is_some()
                        && *kind == "string"
                        && !into.audio_codecs.contains(&value)
                    {
                        into.audio_codecs.push(value.clone());
                    }
                    if depth == 1 {
                        match pending_key.as_deref() {
                            Some("ModelNumStr") => into.model_number = Some(value),
                            Some("SerialNumber") => into.serial = Some(value),
                            Some("FireWireGUID") => into.guid = Some(clean_guid(&value)),
                            _ => {}
                        }
                    }
                }
                pending_key = None;
            }
            _ => {}
        }
        i += 1;
    }
}

/// Reads SysInfo and SysInfoExtended; missing or unreadable files just give less information.
pub fn read(root: &Path) -> SysInfo {
    let dir = root.join("iPod_Control/Device");
    let mut info = SysInfo::default();
    if let Ok(bytes) = std::fs::read(dir.join("SysInfo")) {
        parse_sysinfo(&String::from_utf8_lossy(&bytes), &mut info);
    }
    if let Ok(bytes) = std::fs::read(dir.join("SysInfoExtended")) {
        parse_extended(&String::from_utf8_lossy(&bytes), &mut info);
    }
    info
}

/// The product name for a model number, for the iPod classic models. The letter in front of the
/// code ("xMB565") is dropped.
pub fn model_name(model_number: &str) -> Option<&'static str> {
    let code = model_number
        .trim()
        .trim_start_matches(|c: char| c.is_ascii_lowercase());
    let code = code.get(..5)?.to_ascii_uppercase();
    Some(match code.as_str() {
        "MB029" | "MB147" => "iPod classic 80 GB",
        "MB145" | "MB150" => "iPod classic 160 GB",
        "MB562" | "MB565" => "iPod classic 120 GB",
        "MC293" | "MC297" => "iPod classic 160 GB (2009)",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_plain_sysinfo() {
        let mut info = SysInfo::default();
        parse_sysinfo(
            "BoardHwName: iPod M25\npszSerialNumber: 8L812345\nModelNumStr: xMB565\nFirewireGuid: 0x000a270012345678\n",
            &mut info,
        );
        assert_eq!(info.model_number.as_deref(), Some("xMB565"));
        assert_eq!(info.serial.as_deref(), Some("8L812345"));
        assert_eq!(info.guid.as_deref(), Some("000A270012345678"));
    }

    #[test]
    fn reads_the_property_list() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
  <key>FireWireGUID</key><string>000A270012345678</string>
  <key>ModelNumStr</key><string>MC297</string>
  <key>SerialNumber</key><string>9C912345</string>
  <key>FamilyID</key><integer>11</integer>
  <key>AudioCodecs</key>
  <dict><key>1</key><dict><key>Name</key><string>MP3</string></dict>
        <key>AAC</key><array><string>LC</string></array></dict>
  <key>After</key><string>ignored</string>
</dict></plist>"#;
        let mut info = SysInfo::default();
        parse_extended(xml, &mut info);
        assert_eq!(info.model_number.as_deref(), Some("MC297"));
        assert_eq!(info.serial.as_deref(), Some("9C912345"));
        assert_eq!(info.guid.as_deref(), Some("000A270012345678"));
        assert!(info.audio_codecs.iter().any(|c| c == "MP3"));
        assert!(info.audio_codecs.iter().any(|c| c == "AAC"));
        assert!(!info.audio_codecs.iter().any(|c| c == "ignored"));
    }

    #[test]
    fn names_classic_models() {
        assert_eq!(model_name("xMB565"), Some("iPod classic 120 GB"));
        assert_eq!(model_name("MC297"), Some("iPod classic 160 GB (2009)"));
        assert_eq!(model_name("xZZ999"), None);
    }

    #[test]
    fn missing_files_give_nothing() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(read(dir.path()), SysInfo::default());
    }
}
