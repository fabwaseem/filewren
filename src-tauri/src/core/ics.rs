// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
//! Reminders as a calendar file, so they work in any calendar and on a phone.
use super::parse;

pub struct Event {
    pub uid: String,
    pub date: String,
    pub summary: String,
    pub description: String,
    pub lead_days: i64,
}

fn esc(s: &str) -> String {
    s.replace('\\', "\\\\").replace(';', "\\;").replace(',', "\\,").replace(['\r', '\n'], " ")
}

/// Lines may hold 75 bytes; longer ones continue after a line break and a blank.
fn fold(l: &str) -> String {
    let mut out = String::new();
    let mut n = 0;
    for c in l.chars() {
        if n + c.len_utf8() > 74 {
            out.push_str("\r\n ");
            n = 1;
        }
        out.push(c);
        n += c.len_utf8();
    }
    out + "\r\n"
}

pub fn calendar(events: &[Event], stamp: &str) -> String {
    let mut o = String::from("BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Filewren//Reminders//EN\r\nCALSCALE:GREGORIAN\r\n");
    for e in events {
        let Some(d) = parse::parse_iso(&e.date) else { continue };
        let day = |d| parse::format_iso(d).replace('-', "");
        for l in [
            "BEGIN:VEVENT".to_string(),
            format!("UID:{}", e.uid),
            format!("DTSTAMP:{stamp}"),
            format!("DTSTART;VALUE=DATE:{}", day(d)),
            format!("DTEND;VALUE=DATE:{}", day(parse::add_days(d, 1))),
            format!("SUMMARY:{}", esc(&e.summary)),
            format!("DESCRIPTION:{}", esc(&e.description)),
            "TRANSP:TRANSPARENT".into(),
            "BEGIN:VALARM".into(),
            "ACTION:DISPLAY".into(),
            format!("DESCRIPTION:{}", esc(&e.summary)),
            // Nine in the morning, the chosen number of days before.
            format!("TRIGGER:{}", if e.lead_days > 0 { format!("-P{}DT15H", e.lead_days - 1) } else { "PT9H".into() }),
            "END:VALARM".into(),
            "END:VEVENT".into(),
        ] {
            o.push_str(&fold(&l));
        }
    }
    o + "END:VCALENDAR\r\n"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_are_whole_days_with_an_alarm() {
        let c = calendar(&[Event { uid: "1@filewren".into(), date: "2026-12-31".into(), summary: "Renew: Harbour Mutual, home; cover".into(), description: "ü".repeat(80), lead_days: 7 }], "20261224T100000Z");
        assert!(c.contains("DTSTART;VALUE=DATE:20261231\r\nDTEND;VALUE=DATE:20270101\r\n"));
        assert!(c.contains("SUMMARY:Renew: Harbour Mutual\\, home\\; cover\r\n"));
        assert!(c.contains("TRIGGER:-P6DT15H"));
        assert!(c.lines().all(|l| l.len() <= 75));
        assert!(c.ends_with("END:VCALENDAR\r\n"));
    }
}
