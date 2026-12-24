// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
//! The lookout on the invented sample archive: every claim it makes about these papers was checked by hand.
use filewren_lib::core::pay::Match;
use filewren_lib::engine::archive::{Archive, Slip};
use filewren_lib::engine::lookout::Look;
use filewren_lib::engine::reader::{self, Hub};
use filewren_lib::engine::render::{PDFIUM, Renderer};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

struct Desk {
    _dir: tempfile::TempDir,
    a: Arc<Archive>,
    hub: Arc<Hub>,
}
impl Desk {
    fn new() -> Desk {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let dir = tempfile::tempdir().unwrap();
        let a = Arc::new(Archive::open(&dir.path().join("archive"), Some(&dir.path().join("cat.db")), true).unwrap());
        a.fill_sample(&root.join("resources/sample")).unwrap();
        let hub = Arc::new(Hub::new(Renderer::start(root.join("resources/pdfium").join(PDFIUM)), root.join("resources/tessdata"), Box::new(|_, _| {})));
        hub.set_archive(Some(a.clone()));
        reader::start(&hub, 2);
        hub.nudge();
        let t = Instant::now();
        while a.search("", Some("any"), "date").unwrap().ids.iter().any(|i| !matches!(a.detail(*i).unwrap().row.reading.as_str(), "done")) {
            assert!(t.elapsed() < Duration::from_secs(150), "reading takes too long");
            std::thread::sleep(Duration::from_millis(60));
        }
        Desk { _dir: dir, a, hub }
    }
    fn id(&self, name: &str) -> i64 {
        self.a.search("", Some("any"), "date").unwrap().ids.into_iter().find(|i| self.a.detail(*i).unwrap().row.source_name == name).unwrap_or_else(|| panic!("no {name}"))
    }
}
impl Drop for Desk {
    fn drop(&mut self) {
        self.hub.set_archive(None);
        for e in self.a.search("", Some("any"), "date").unwrap().ids {
            filewren_lib::core::intake::release(&self.a.path_of(e).unwrap());
        }
    }
}
fn show(l: &Look) -> Vec<(String, String, String)> {
    l.findings.iter().filter(|f| f.state == "open").map(|f| (f.what.to_string(), f.sender.clone(), f.date.clone())).collect()
}

#[test]
fn it_notices_what_a_person_would_have_to_remember() {
    let d = Desk::new();
    let l = d.a.look().unwrap();
    let have = show(&l);
    let is = |what: &str, sender: &str, date: &str| assert!(have.iter().any(|h| h.0 == what && h.1.eq_ignore_ascii_case(sender) && h.2 == date), "{what} {sender} {date} not in {have:#?}");
    is("missing", "Kingsmere Savings Bank", "2026-10-30");
    is("rise", "Hollis & Wren Mutual", "2026-02-08");
    is("notice", "Skylark Broadband", "2027-01-21");
    is("differs", "Ravelin Garage", "2026-11-09");
    is("late", "Heliotrope Energy", "2026-12-02");
    is("twice", "Quillfeather Gym", "2026-11-17");
    is("nopaper", "Kingsmere Savings Bank", "2026-11-30");
    // And nothing it should not: no alarm about water, pay or the car.
    assert!(!have.iter().any(|h| h.1 == "Tarnbrook Water" || h.1 == "Pemberley Joinery Ltd"), "{have:#?}");
    let rise = l.findings.iter().find(|f| f.what == "rise").unwrap();
    assert_eq!((rise.was.as_ref().unwrap().minor, rise.now.as_ref().unwrap().minor), (27490, 31840));

    // Every statement adds up to the penny.
    assert_eq!(l.accounts.len(), 4);
    assert!(l.accounts.iter().all(|a| a.off == Some(0)), "{:#?}", l.accounts);
    let nov = d.id("bank-statement.pdf");
    let (_, lines) = &l.lines[&nov];
    let of = |t: &str| lines.iter().find(|x| x.line.text.to_lowercase().contains(t)).unwrap_or_else(|| panic!("{t}: {lines:#?}"));
    assert!(matches!(of("tarnbrook").found, Match::Paper { .. }) && matches!(of("skylark").found, Match::Paper { .. }) && matches!(of("pemberley").found, Match::Paper { .. }));
    assert!(matches!(of("ravelin").found, Match::Differs { by: 1000, .. }));
    assert_eq!(of("quillfeather").found, Match::None);

    // Dealing with things.
    let bare = |a: &Archive| a.look().unwrap().accounts.iter().find(|x| x.doc == nov).unwrap().bare;
    let n = bare(&d.a);
    d.a.bank_mark(nov, &of("quillfeather").key, "needless", None, true).unwrap();
    assert_eq!(bare(&d.a), n - 2);
    assert!(!show(&d.a.look().unwrap()).iter().any(|f| f.0 == "twice"));
    d.a.bank_mark(nov, &of("quillfeather").key, "", None, false).unwrap();
    assert_eq!(bare(&d.a), n);
    let miss = l.findings.iter().find(|f| f.what == "missing").unwrap();
    d.a.mind(&miss.key, "done", None).unwrap();
    assert!(!show(&d.a.look().unwrap()).iter().any(|f| f.0 == "missing"));
    d.a.mind(&miss.key, "", None).unwrap();
    d.a.mind(&miss.key, "later", Some("2027-01-05")).unwrap();
    assert_eq!(d.a.look().unwrap().findings.iter().find(|f| f.key == miss.key).unwrap().state, "later");
    assert!(d.a.mind("../../x", "done", None).is_err());
    let s = l.series.iter().find(|s| s.sender == "Kingsmere Savings Bank").unwrap();
    assert_eq!(s.rhythm.every, 1);
    d.a.mind(&miss.key, "", None).unwrap();
    d.a.mind(&s.key, "off", None).unwrap();
    assert!(!show(&d.a.look().unwrap()).iter().any(|f| f.0 == "missing"));

    // Told once, not every half hour.
    assert!(d.a.news().unwrap() > 3);
    assert_eq!(d.a.news().unwrap(), 0);

    // A trusted sender files itself, and a correction ends that.
    let bill = d.id("Scan 0001.pdf");
    assert!(d.a.file_trusted(0).unwrap().is_empty());
    d.a.trust("Tarnbrook Water", true).unwrap();
    assert!(d.a.file_trusted(bill).unwrap().is_empty(), "somebody is looking at it");
    assert_eq!(d.a.file_trusted(0).unwrap(), [bill]);
    let x = d.a.detail(bill).unwrap();
    assert!(x.row.by_itself && !x.row.checked && x.row.state == "filed" && x.reminders.iter().any(|r| r.date == "2027-01-11"));
    assert_eq!(d.a.search("is:self", None, "date").unwrap().ids, [bill]);
    d.a.undo().unwrap();
    assert_eq!(d.a.detail(bill).unwrap().row.state, "inbox");
    d.a.file_trusted(0).unwrap();
    let r = d.a.detail(bill).unwrap().row;
    d.a.file(bill, &Slip { date: r.date, sender: r.sender, kind: Some("Letter".into()), drawer: r.drawer, ..Default::default() }).unwrap();
    assert!(d.a.trusted().unwrap().is_empty());
}
