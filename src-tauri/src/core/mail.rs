// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
//! Attachments out of saved emails: .eml, and .msg as Outlook writes it.
use crate::error::{AppError, Res};
use mail_parser::MessageParser;
use std::io::{Cursor, Read};

#[derive(Debug, Default)]
pub struct Mail {
    pub subject: Option<String>,
    pub from: Option<String>,
    /// YYYY-MM-DD
    pub date: Option<String>,
    pub attachments: Vec<(String, Vec<u8>)>,
}

fn unreadable() -> AppError {
    AppError::new("mail", "This email file could not be read.", "Save the message again from your mail program, or save its attachments and add those.")
}

pub fn eml(raw: &[u8]) -> Res<Mail> {
    let m = MessageParser::default().parse(raw).ok_or_else(unreadable)?;
    let from = m.from().and_then(|a| a.first().and_then(|b| b.name().or(b.address()).map(str::to_string)));
    if from.is_none() && m.subject().is_none() && m.attachments().next().is_none() {
        return Err(unreadable());
    }
    let mut out = Mail { subject: m.subject().map(str::to_string), from, date: m.date().map(|d| format!("{:04}-{:02}-{:02}", d.year, d.month, d.day)), attachments: vec![] };
    for a in m.attachments() {
        if let Some(inner) = a.nested() {
            // A forwarded message: take what is attached to it.
            out.attachments.extend(inner.attachments().map(|b| (b.attachment_name().unwrap_or("attachment").to_string(), b.decoded().into_owned())));
        } else {
            out.attachments.push((a.attachment_name().unwrap_or("attachment").to_string(), a.decoded().into_owned()));
        }
    }
    Ok(out)
}

type Compound<'a> = cfb::CompoundFile<Cursor<&'a [u8]>>;

fn stream(c: &mut Compound, path: &str) -> Option<Vec<u8>> {
    let mut v = Vec::new();
    c.open_stream(path).ok()?.read_to_end(&mut v).ok()?;
    Some(v)
}

/// A text property, stored as UTF-16 or in an older single-byte form.
fn text(c: &mut Compound, dir: &str, tag: &str) -> Option<String> {
    let s = match stream(c, &format!("{dir}/__substg1.0_{tag}001F")) {
        Some(v) => String::from_utf16_lossy(&v.as_chunks::<2>().0.iter().map(|b| u16::from_le_bytes(*b)).collect::<Vec<_>>()),
        None => stream(c, &format!("{dir}/__substg1.0_{tag}001E"))?.iter().map(|b| *b as char).collect(),
    };
    let s = s.trim_end_matches('\0').trim().to_string();
    (!s.is_empty()).then_some(s)
}

/// Delivery or submission time from the fixed-size properties of the message.
fn msg_date(c: &mut Compound) -> Option<String> {
    let p = stream(c, "/__properties_version1.0")?;
    for want in [0x0039_0040u32, 0x0E06_0040] {
        for e in p.get(32..)?.as_chunks::<16>().0 {
            if u32::from_le_bytes([e[0], e[1], e[2], e[3]]) == want {
                let ticks = u64::from_le_bytes([e[8], e[9], e[10], e[11], e[12], e[13], e[14], e[15]]);
                let secs = (ticks / 10_000_000) as i64 - 11_644_473_600;
                let d = time::OffsetDateTime::from_unix_timestamp(secs).ok()?.date();
                return Some(super::parse::format_iso(d));
            }
        }
    }
    None
}

pub fn msg(raw: &[u8]) -> Res<Mail> {
    let mut c = Compound::open(Cursor::new(raw)).map_err(|_| unreadable())?;
    let mut out = Mail { subject: text(&mut c, "", "0037"), from: text(&mut c, "", "0C1A").or_else(|| text(&mut c, "", "0042")), date: msg_date(&mut c), attachments: vec![] };
    let dirs: Vec<String> = c.read_storage("/").map_err(|_| unreadable())?.filter(|e| e.name().starts_with("__attach_version1.0_")).map(|e| format!("/{}", e.name())).collect();
    for d in dirs {
        let name = text(&mut c, &d, "3707").or_else(|| text(&mut c, &d, "3704")).unwrap_or_else(|| "attachment".into());
        if let Some(data) = stream(&mut c, &format!("{d}/__substg1.0_37010102")) {
            out.attachments.push((name, data));
        }
    }
    if out.subject.is_none() && out.from.is_none() && out.attachments.is_empty() {
        return Err(unreadable());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn eml_with_attachment() {
        let raw = b"From: Northmoor Energy <bills@northmoor.example>\r\nTo: m@example.com\r\nSubject: =?utf-8?q?Your_bill_=E2=82=AC?=\r\nDate: Sat, 14 Mar 2026 09:30:00 +0000\r\nMIME-Version: 1.0\r\nContent-Type: multipart/mixed; boundary=b\r\n\r\n--b\r\nContent-Type: text/plain\r\n\r\nHello\r\n--b\r\nContent-Type: application/pdf; name=\"bill.pdf\"\r\nContent-Disposition: attachment; filename=\"bill.pdf\"\r\nContent-Transfer-Encoding: base64\r\n\r\nJVBERi0x\r\n--b--\r\n";
        let m = eml(raw).unwrap();
        assert_eq!(m.subject.as_deref(), Some("Your bill €"));
        assert_eq!(m.from.as_deref(), Some("Northmoor Energy"));
        assert_eq!(m.date.as_deref(), Some("2026-03-14"));
        assert_eq!(m.attachments, [("bill.pdf".to_string(), b"%PDF-1".to_vec())]);
        assert!(eml(b"").is_err());
    }

    #[test]
    fn outlook_message() {
        let mut c = cfb::CompoundFile::create(Cursor::new(Vec::new())).unwrap();
        let u = |s: &str| s.encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<u8>>();
        let mut put = |p: &str, d: &[u8]| c.create_stream(p).unwrap().write_all(d).unwrap();
        put("/__substg1.0_0037001F", &u("Rechnung März"));
        put("/__substg1.0_0C1A001F", &u("Tischlerei Holm"));
        let ticks = (1_773_480_600u64 + 11_644_473_600) * 10_000_000;
        let mut p = vec![0u8; 32];
        p.extend(0x0039_0040u32.to_le_bytes());
        p.extend([0; 4]);
        p.extend(ticks.to_le_bytes());
        put("/__properties_version1.0", &p);
        c.create_storage("/__attach_version1.0_#00000000").unwrap();
        let mut put = |p: &str, d: &[u8]| c.create_stream(p).unwrap().write_all(d).unwrap();
        put("/__attach_version1.0_#00000000/__substg1.0_3707001F", &u("rechnung.pdf"));
        put("/__attach_version1.0_#00000000/__substg1.0_37010102", b"%PDF-1.7");
        let raw = c.into_inner().into_inner();
        let m = msg(&raw).unwrap();
        assert_eq!((m.subject.as_deref(), m.from.as_deref(), m.date.as_deref()), (Some("Rechnung März"), Some("Tischlerei Holm"), Some("2026-03-14")));
        assert_eq!(m.attachments, [("rechnung.pdf".to_string(), b"%PDF-1.7".to_vec())]);
        assert!(msg(b"nonsense").is_err());
    }
}
