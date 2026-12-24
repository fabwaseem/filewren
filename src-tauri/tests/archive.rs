// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
//! The promises that matter, tested on real files: an original is never lost or altered, scans can be
//! found by their words, and guesses are good. Needs `python tools/papers.py` once.
use filewren_lib::core::{intake, pdf};
use filewren_lib::engine::archive::{Added, Archive, Origin, ReminderIn, Slip};
use filewren_lib::engine::reader::{self, Hub};
use filewren_lib::engine::render::{PDFIUM, Renderer};
use filewren_lib::engine::watch::{DONE, Watcher};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

static NO: AtomicBool = AtomicBool::new(false);

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}
fn fixtures() -> PathBuf {
    root().join("../.fixtures/papers")
}
fn renderer() -> Renderer {
    static R: OnceLock<Renderer> = OnceLock::new();
    R.get_or_init(|| Renderer::start(root().join("resources/pdfium").join(PDFIUM))).clone()
}
fn hash(p: &Path) -> String {
    intake::hash_file(p, &NO).unwrap().0
}

struct Desk {
    dir: tempfile::TempDir,
    a: Arc<Archive>,
    hub: Arc<Hub>,
}

impl Desk {
    fn new(readers: usize) -> Desk {
        let dir = tempfile::tempdir().unwrap();
        let a = Arc::new(Archive::open(&dir.path().join("archive"), Some(&dir.path().join("cat.db")), false).unwrap());
        let hub = Arc::new(Hub::new(renderer(), root().join("resources/tessdata"), Box::new(|_, _| {})));
        hub.set_archive(Some(a.clone()));
        reader::start(&hub, readers);
        Desk { dir, a, hub }
    }
    fn add(&self, p: &Path) -> i64 {
        match &self.a.add_file(p, &Origin { kind: "file", ..Default::default() }, &NO).unwrap()[0] {
            Added::New { id, .. } => *id,
            x => panic!("{x:?}"),
        }
    }
    fn read(&self) {
        self.hub.nudge();
        let t = Instant::now();
        while self.a.counts().unwrap()[1] > 0 {
            assert!(t.elapsed() < Duration::from_secs(150), "reading takes too long");
            std::thread::sleep(Duration::from_millis(40));
        }
    }
    fn drawer(&self, n: &str) -> i64 {
        self.a.drawers().unwrap().into_iter().find(|d| d.name == n).unwrap().id
    }
    fn find(&self, q: &str) -> Vec<i64> {
        self.a.search(q, Some("any"), "best").unwrap().ids
    }
    fn slip(&self, drawer: &str, date: &str, sender: &str, kind: &str) -> Slip {
        Slip { date: Some(date.into()), sender: Some(sender.into()), kind: Some(kind.into()), drawer: Some(self.drawer(drawer)), ..Default::default() }
    }
}
impl Drop for Desk {
    fn drop(&mut self) {
        self.hub.set_archive(None);
        fn free(d: &Path) {
            for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
                if e.path().is_dir() { free(&e.path()) } else { intake::release(&e.path()) }
            }
        }
        free(self.dir.path());
    }
}

fn all_files(d: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(d).unwrap().flatten() {
        if e.path().is_dir() { all_files(&e.path(), out) } else { out.push(e.path()) }
    }
}

#[test]
fn originals_survive_everything() {
    let d = Desk::new(0);
    let src = d.dir.path().join("from");
    std::fs::create_dir(&src).unwrap();
    let mut sums = BTreeMap::new();
    for e in std::fs::read_dir(root().join("resources/sample")).unwrap().flatten().chain(std::fs::read_dir(fixtures()).unwrap().flatten()) {
        let n = e.file_name().to_string_lossy().to_string();
        if e.path().is_file() && !n.ends_with(".json") && !n.ends_with(".eml") {
            std::fs::copy(e.path(), src.join(&n)).unwrap();
            sums.insert(n, hash(&e.path()));
        }
    }
    let mut ids = Vec::new();
    for (n, h) in &sums {
        let before = std::fs::metadata(src.join(n)).unwrap().modified().unwrap();
        match &d.a.add_file(&src.join(n), &Origin { kind: "file", ..Default::default() }, &NO).unwrap()[0] {
            Added::New { id, .. } => {
                assert_eq!(&hash(&d.a.path_of(*id).unwrap()), h, "{n}");
                assert!(std::fs::metadata(d.a.path_of(*id).unwrap()).unwrap().permissions().readonly());
                ids.push((*id, h.clone()));
            }
            Added::Duplicate { .. } => {}
            Added::Skipped { .. } => assert!(["not really.pdf", "empty.pdf"].contains(&n.as_str()), "{n}"),
        }
        assert_eq!(&hash(&src.join(n)), h, "the source was touched: {n}");
        assert_eq!(std::fs::metadata(src.join(n)).unwrap().modified().unwrap(), before);
    }
    assert!(ids.len() >= 38, "{}", ids.len());
    let whole = |when: &str| {
        for (id, h) in &ids {
            assert_eq!(&intake::hash_bytes(&d.a.bytes(*id).unwrap()), h, "{when} {id}");
        }
    };
    // Filing under the very same name must number the files, never overwrite one.
    for (id, _) in &ids {
        d.a.file(*id, &Slip { notes: "x".into(), reminders: vec![ReminderIn { kind: "Payment".into(), date: "2027-01-02".into(), lead: 3, note: String::new() }], tags: vec!["one".into()], ..d.slip("Money", "2026-01-01", "Same: Sender/..\\ <x>", "Bill") }).unwrap();
    }
    whole("filed");
    let folder = d.a.root.join("Money");
    let mut held = Vec::new();
    all_files(&folder, &mut held);
    assert_eq!(held.len(), ids.len(), "every document has a file of its own");
    d.a.undo().unwrap();
    whole("undone");
    let some: Vec<i64> = ids.iter().map(|i| i.0).take(8).collect();
    d.a.move_to(&some, d.drawer("Tax")).unwrap();
    d.a.discard(&some).unwrap();
    whole("discarded");
    d.a.restore(&some).unwrap();
    whole("restored");
    d.a.drawer_rename(d.drawer("Tax"), "Tax & fees").unwrap();
    whole("drawer renamed");
    let l = d.drawer("Tax & fees");
    d.a.lock_new(l, "a long enough phrase", |_, _| Ok(())).unwrap();
    whole("locked and open");
    let mut enc = Vec::new();
    all_files(&d.a.root.join("Tax & fees"), &mut enc);
    assert!(enc.iter().all(|p| !std::fs::read(p).unwrap().starts_with(b"%PDF")), "a plain file is left in a locked drawer");
    d.a.relock(l).unwrap();
    assert!(d.a.bytes(some[0]).is_err());
    assert!(d.a.unlock(l, "wrong phrase here").is_err());
    d.a.unlock(l, "a long enough phrase").unwrap();
    whole("unlocked again");
    d.a.remove_lock(l, |_, _| Ok(())).unwrap();
    whole("lock removed");
    let r = d.a.verify(&NO, |_, _| {}).unwrap();
    assert!(r.missing.is_empty() && r.altered.is_empty() && r.strays.is_empty(), "{r:?}");
    assert_eq!(r.good, ids.len());
    let out = d.dir.path().join("out");
    d.a.export_all(&out, &NO, |_, _| {}).unwrap();
    let mut o = Vec::new();
    all_files(&out, &mut o);
    let got: std::collections::HashSet<String> = o.iter().map(|p| hash(p)).collect();
    assert!(ids.iter().all(|(_, h)| got.contains(h)), "export holds every original");
}

#[test]
fn a_crash_halfway_loses_nothing() {
    let d = Desk::new(0);
    let id = d.add(&fixtures().join("scan-deu.pdf"));
    let h = hash(&fixtures().join("scan-deu.pdf"));
    // Stopped after the file moved but before the catalogue knew.
    let from = d.a.path_of(id).unwrap();
    let to = d.a.root.join("Money");
    std::fs::create_dir_all(&to).unwrap();
    std::fs::rename(&from, to.join("moved.pdf")).unwrap();
    let c = rusqlite::Connection::open(d.dir.path().join("cat.db")).unwrap();
    c.execute("UPDATE docs SET moving_to = 'Money/moved.pdf', reading = 'reading'", []).unwrap();
    // Stopped after a copy arrived but before it was written down, and in the middle of a copy.
    std::fs::copy(fixtures().join("scan-fra.pdf"), d.a.root.join("Inbox/late.pdf")).unwrap();
    std::fs::write(d.a.root.join("Inbox/.filewren-part-9"), b"half").unwrap();
    let b = Archive::open(&d.a.root, Some(&d.dir.path().join("cat.db")), false).unwrap();
    assert_eq!(intake::hash_bytes(&b.bytes(id).unwrap()), h);
    assert_eq!(b.count().unwrap(), 2, "the late copy was found");
    assert!(!b.root.join("Inbox/.filewren-part-9").exists());
}

#[test]
fn duplicates_damage_and_changes_are_noticed() {
    let d = Desk::new(0);
    let f = fixtures().join("scan-deu.pdf");
    let id = d.add(&f);
    let copy = d.dir.path().join("same content.pdf");
    std::fs::copy(&f, &copy).unwrap();
    assert!(matches!(&d.a.add_file(&copy, &Origin::default(), &NO).unwrap()[0], Added::Duplicate { id: x, .. } if *x == id));
    assert_eq!(std::fs::read_dir(d.a.root.join("Inbox")).unwrap().count(), 1);
    // If our own copy was damaged, the same file coming in again is not thrown away.
    let p = d.a.path_of(id).unwrap();
    intake::release(&p);
    std::fs::write(&p, b"%PDF-broken").unwrap();
    assert!(matches!(&d.a.add_file(&copy, &Origin::default(), &NO).unwrap()[0], Added::New { .. }));
    let other = d.add(&fixtures().join("scan-fra.pdf"));
    let q = d.a.path_of(other).unwrap();
    std::fs::create_dir_all(d.a.root.join("Car")).unwrap();
    intake::release(&q);
    std::fs::rename(&q, d.a.root.join("Car/renamed by hand.pdf")).unwrap();
    std::fs::copy(fixtures().join("scan-ita.pdf"), d.a.root.join("Car/new one.pdf")).unwrap();
    let r = d.a.verify(&NO, |_, _| {}).unwrap();
    assert_eq!((r.altered.len(), r.found_again.len(), r.strays.len(), r.missing.len()), (1, 1, 1, 0), "{r:?}");
    assert!(d.a.bytes(other).is_ok());
    assert_eq!(d.a.adopt(&r.strays).unwrap(), 1);
}

#[test]
fn reads_eight_languages() {
    let d = Desk::new(2);
    let cases = [("deu", "Königstraße", "2026-03-12", 8430), ("fra", "électricité", "2026-02-05", 6175), ("spa", "trimestre", "2026-05-09", 3720), ("ita", "rifiuti", "2026-06-18", 11200), ("nld", "rekening", "2026-08-21", 4560), ("por", "consumo", "2026-10-03", 2990), ("pol", "zużycie", "2026-11-14", 15240)];
    let mut ids = Vec::new();
    for (l, ..) in &cases {
        let f = fixtures().join(format!("scan-{l}.pdf"));
        match &d.a.add_file(&f, &Origin { kind: "file", languages: Some(l.to_string()), ..Default::default() }, &NO).unwrap()[0] {
            Added::New { id, .. } => ids.push(*id),
            x => panic!("{x:?}"),
        }
    }
    d.read();
    let mut wrong = Vec::new();
    for ((l, word, date, amount), id) in cases.iter().zip(&ids) {
        let x = d.a.detail(*id).unwrap();
        if !d.find(word).contains(id) { wrong.push(format!("{l}: “{word}” not found")) }
        if x.row.date.as_deref() != Some(date) { wrong.push(format!("{l}: date {:?}", x.row.date)) }
        if x.row.amount != Some(*amount) { wrong.push(format!("{l}: amount {:?}", x.row.amount)) }
        println!("{l}: {:?} {:?} {:?} conf {:?} skew {:.1}", x.row.sender, x.row.kind, x.row.amount, x.page_list[0].conf, x.page_list[0].skew);
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    // Accents can be left out when searching.
    assert!(d.find("konigstrasse").contains(&ids[0]) || d.find("konigstraße").contains(&ids[0]));
}

#[test]
fn turned_crooked_and_blank_pages() {
    let d = Desk::new(2);
    let up = d.add(&fixtures().join("upside-down.pdf"));
    let side = d.add(&fixtures().join("sideways.pdf"));
    let skew = d.add(&fixtures().join("skew-minus-6.pdf"));
    let three = d.add(&fixtures().join("three-pages-blank-middle.pdf"));
    let tif = d.add(&fixtures().join("two-pages.tif"));
    d.read();
    let page = |id: i64, n: usize| d.a.detail(id).unwrap().page_list[n].clone();
    assert_eq!(page(up, 0).rotation, 180);
    assert!([90, 270].contains(&page(side, 0).rotation), "{:?}", page(side, 0));
    assert!((page(skew, 0).skew.abs() - 6.0).abs() < 0.6, "{:?}", page(skew, 0));
    for id in [up, side, skew, tif] {
        assert!(d.find("Corvane Pico").contains(&id), "{id}");
    }
    assert!(page(three, 1).blank && page(three, 1).hidden && !page(three, 0).blank && !page(three, 2).blank);
    assert!(d.find("porcelain crown").contains(&three));
    // The searchable copy: straight, without the blank page, and other programs find its words.
    let h = hash(&d.a.path_of(three).unwrap());
    let s = d.a.searchable(three, &d.hub.renderer).unwrap();
    assert_eq!(pdf::count(&s).unwrap(), 2);
    std::fs::write(root().join("../.fixtures/out-searchable.pdf"), &s).unwrap();
    std::fs::write(root().join("../.fixtures/out-searchable-side.pdf"), d.a.searchable(side, &d.hub.renderer).unwrap()).unwrap();
    std::fs::write(root().join("../.fixtures/out-searchable-tif.pdf"), d.a.searchable(tif, &d.hub.renderer).unwrap()).unwrap();
    assert_eq!(hash(&d.a.path_of(three).unwrap()), h, "making a copy left the original alone");
    // Show the page again, turn one, and read again.
    d.a.page_show(three, 1, true).unwrap();
    assert_eq!(pdf::count(&d.a.searchable(three, &d.hub.renderer).unwrap()).unwrap(), 3);
    d.a.page_turn(three, 0, 90).unwrap();
    d.read();
    assert_eq!(page(three, 0).rotation, 90);
}

#[test]
fn stacks_split_at_separator_sheets_and_can_be_joined_again() {
    let d = Desk::new(1);
    let part = |n: &str| pdf::Part { date: String::new(), name: n.into(), amount: String::new(), pdf: std::fs::read(root().join("resources/sample").join(n)).unwrap(), password: None };
    // A separator arrives as a scan, a little crooked.
    let s = renderer().with(filewren_lib::engine::render::Lane::Reading, 1, || Ok((pdf::separators(1)?, "pdf".into(), None)), |s| s.draw(0, 1654)).unwrap().straightened(1.3);
    let scanned = pdf::from_pictures(vec![pdf::Sheet { jpeg: s.jpeg(80).unwrap(), w: s.w, h: s.h, dpi: 200.0, words: vec![] }]).unwrap();
    let sep = pdf::Part { date: String::new(), name: "s".into(), amount: String::new(), pdf: scanned, password: None };
    let b = pdf::bundle(&pdf::Cover { title: "x".into(), note: String::new(), made: String::new(), totals: vec![] }, vec![part("garage.pdf"), sep, part("home-policy.pdf")], |_| Ok(())).unwrap();
    // Without the cover page of the bundle: one page, separator, two pages.
    let stack = pdf::extract(&b, None, &[1, 2, 3, 4]).unwrap();
    let f = d.dir.path().join("stack.pdf");
    std::fs::write(&f, &stack).unwrap();
    d.add(&f);
    d.read();
    let ids = d.a.search("", Some("inbox"), "added").unwrap().ids;
    let mut pages: Vec<i64> = d.a.rows(&ids, "").unwrap().iter().map(|r| r.pages).collect();
    pages.sort();
    assert_eq!(pages, [1, 2], "split by itself, without the separator sheet");
    let keep = d.a.detail(ids[0]).unwrap().keep.unwrap();
    assert_eq!(hash(&d.a.root.join(&keep.path)), intake::hash_bytes(&stack), "the whole stack is kept");
    let whole = d.a.unsplit(keep.id).unwrap();
    assert_eq!(intake::hash_bytes(&d.a.bytes(whole).unwrap()), intake::hash_bytes(&stack));
    d.read();
    assert_eq!(d.a.search("", Some("inbox"), "added").unwrap().ids, vec![whole]);
}

#[test]
fn email_password_and_watched_folder() {
    let d = Desk::new(1);
    let v = d.a.add_file(&fixtures().join("statement mail.eml"), &Origin { kind: "file", ..Default::default() }, &NO).unwrap();
    assert_eq!(v.len(), 1, "the logo is not a document: {v:?}");
    let Added::New { id: mail, .. } = v[0] else { panic!() };
    let locked = d.add(&fixtures().join("protected.pdf"));
    let bad = d.add(&fixtures().join("damaged.pdf"));
    d.read();
    let k = d.a.detail(mail).unwrap().keep.unwrap();
    assert_eq!(hash(&d.a.root.join(k.path)), hash(&fixtures().join("statement mail.eml")));
    assert_eq!(d.a.rows(&[locked], "").unwrap()[0].reading, "password");
    assert_eq!(d.a.rows(&[bad], "").unwrap()[0].reading, "failed");
    d.a.set_password(locked, "wrong").unwrap();
    d.hub.renderer.forget(None);
    d.read();
    assert_eq!(d.a.rows(&[locked], "").unwrap()[0].reading, "password");
    d.a.set_password(locked, "canal-museum").unwrap();
    d.hub.renderer.forget(None);
    d.read();
    assert!(d.find("canal museum").contains(&locked));

    let w = d.dir.path().join("watched");
    std::fs::create_dir(&w).unwrap();
    std::fs::copy(fixtures().join("scan-deu.pdf"), w.join("old.pdf")).unwrap();
    d.a.watch_add(&w, "move", false).unwrap();
    assert!(d.a.watch_add(&d.a.root, "leave", false).is_err());
    let mut x = Watcher::default();
    assert!(x.look(&d.a).unwrap().is_empty());
    std::fs::copy(fixtures().join("scan-fra.pdf"), w.join("new.pdf")).unwrap();
    assert!(x.look(&d.a).unwrap().is_empty(), "first look only notes the size");
    assert_eq!(x.look(&d.a).unwrap().len(), 1);
    assert_eq!(hash(&w.join(DONE).join("new.pdf")), hash(&fixtures().join("scan-fra.pdf")));
    assert!(w.join("old.pdf").exists());
    assert!(x.look(&d.a).unwrap().is_empty());
}

#[test]
fn sample_is_useful_and_guesses_are_right() {
    let d = Desk::new(2);
    d.a.fill_sample(&root().join("resources/sample")).unwrap();
    let t = Instant::now();
    d.read();
    println!("sample inbox read in {:?}", t.elapsed());
    let ids = d.a.search("", Some("inbox"), "added").unwrap().ids;
    for r in d.a.rows(&ids, "").unwrap() {
        let f = d.a.detail(r.id).unwrap().facts;
        println!("{} | {:?} {:.2} | {:?} {:.2} | {:?} {:.2} | {:?} {} | {:?} | {:?}", r.source_name, r.date, f.date.as_ref().map_or(0., |g| g.sure), r.sender, f.sender.as_ref().map_or(0., |g| g.sure), r.kind, f.kind.as_ref().map_or(0., |g| g.sure), r.amount, r.currency.unwrap_or_default(), f.reminders.iter().map(|x| (&x.kind, &x.guess.value)).collect::<Vec<_>>(), r.drawer);
    }
    println!("rules: {:#?}", d.a.rules().unwrap().iter().map(|r| &r.sentence).collect::<Vec<_>>());
    let get = |n: &str| d.a.rows(&ids, "").unwrap().into_iter().find(|r| r.source_name == n).unwrap();
    let w = get("Scan 0001.pdf");
    assert_eq!((w.date.as_deref(), w.sender.as_deref(), w.kind.as_deref(), w.amount), (Some("2026-12-14"), Some("Tarnbrook Water"), Some("Bill"), Some(6752)));
    assert_eq!(w.drawer, Some(d.drawer("Household")));
    let r = get("photo receipt.jpg");
    assert_eq!((r.date.as_deref(), r.sender.as_deref(), r.kind.as_deref(), r.amount), (Some("2026-12-19"), Some("Fernbridge Grocers"), Some("Receipt"), Some(2361)));
    let k = get("Kaufvertrag Fahrrad.pdf");
    assert_eq!((k.date.as_deref(), k.amount, k.currency.as_deref()), (Some("2026-12-03"), Some(118890), Some("EUR")));
    assert_eq!(d.a.bundles().unwrap()[0].docs.len(), 6);
    let b = d.a.bundles().unwrap().remove(0);
    let p = d.a.bundle_pdf(&b.name, "", &b.docs, &d.hub.renderer, &NO, |_, _| {}).unwrap();
    assert_eq!(pdf::count(&p).unwrap(), 7);
    std::fs::write(root().join("../.fixtures/out-bundle.pdf"), &p).unwrap();
    assert!(d.a.bundle_zip(&b.docs, &NO, |_, _| {}).unwrap().starts_with(b"PK"));
}

#[test]
fn learns_from_a_correction_and_says_so() {
    let d = Desk::new(1);
    let s = root().join("resources/sample");
    let one = d.add(&s.join("heliotrope-energy-2026-03.pdf"));
    let waiting = d.add(&s.join("heliotrope-energy-2026-09.pdf"));
    d.read();
    d.a.tag(&[waiting], "mine", true).unwrap();
    let l = d.a.file(one, &Slip { tags: vec!["power".into()], ..d.slip("Work", "2026-03-02", "Heliotrope (office)", "Invoice") }).unwrap().learned;
    println!("{l:#?}");
    assert!(!l.is_empty());
    // A paper that was already waiting learns it, too, and keeps the tag that was put on by hand.
    d.a.guess_inbox().unwrap();
    let w = d.a.detail(waiting).unwrap();
    assert_eq!(w.row.sender.as_deref(), Some("Heliotrope (office)"));
    assert!(w.row.tags.contains(&"mine".to_string()));
    assert!(!w.row.checked);
    let two = d.add(&s.join("heliotrope-energy-2026-06.pdf"));
    d.read();
    let x = d.a.detail(two).unwrap();
    assert_eq!((x.row.sender.as_deref(), x.row.drawer), (Some("Heliotrope (office)"), Some(d.drawer("Work"))));
    assert!(x.facts.sender.as_ref().unwrap().rule.is_some(), "the reason names the rule");
    assert!(x.facts.checked.is_empty() && x.row.sure < 1.0, "still a guess");
}

/// Files made to break readers. Each may be refused or marked unreadable, but none may crash, hang,
/// write outside the archive or be altered.
#[test]
fn hostile_files_do_no_harm() {
    let d = Desk::new(2);
    let from = d.dir.path().join("from");
    std::fs::create_dir(&from).unwrap();
    let good = std::fs::read(fixtures().join("scan-deu.pdf")).unwrap();
    let mut flipped = good.clone();
    let mut x = 77u32;
    for _ in 0..400 {
        x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let i = 20 + x as usize % (flipped.len() - 20);
        flipped[i] ^= (x >> 11) as u8 | 1;
    }
    let mut huge_png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
    huge_png.extend([0x00, 0x03, 0x0d, 0x40, 0x00, 0x03, 0x0d, 0x40, 8, 6, 0, 0, 0, 1, 2, 3, 4]);
    let mut huge_tif = b"II*\0\x08\0\0\0\x03\0".to_vec();
    for (tag, v) in [(256u16, 4_000_000_000u32), (257, 4_000_000_000), (273, 8)] {
        huge_tif.extend(tag.to_le_bytes());
        huge_tif.extend([4, 0, 1, 0, 0, 0]);
        huge_tif.extend(v.to_le_bytes());
    }
    // Pages that are their own parents, a page of absurd size, and a document claiming a billion pages.
    let own = b"%PDF-1.4\n1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj\n2 0 obj<</Type/Pages/Kids[2 0 R 2 0 R 3 0 R]/Count 1000000000>>endobj\n3 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 9e9 9e9]>>endobj\ntrailer<</Root 1 0 R>>\n%%EOF".to_vec();
    let script = b"%PDF-1.4\n1 0 obj<</Type/Catalog/Pages 2 0 R/OpenAction<</S/Launch/F(calc.exe)>>/AA<</O<</S/JavaScript/JS(app.alert(1))>>>>>>endobj\n2 0 obj<</Type/Pages/Kids[3 0 R]/Count 1>>endobj\n3 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 300 300]>>endobj\ntrailer<</Root 1 0 R>>\n%%EOF".to_vec();
    let mut mail = b"From: x@example.test\r\nSubject: ../../../evil\r\nMIME-Version: 1.0\r\nContent-Type: multipart/mixed; boundary=b\r\n\r\n--b\r\nContent-Type: application/pdf\r\nContent-Disposition: attachment; filename=\"..\\..\\..\\..\\escaped.pdf\"\r\n\r\n".to_vec();
    mail.extend(&script);
    mail.extend(b"\n% not the same file\n");
    mail.extend(b"\r\n--b--\r\n");
    let deep = (0..3000).map(|i| format!("Content-Type: multipart/mixed; boundary=b{i}\r\n\r\n--b{i}\r\n")).collect::<String>().into_bytes();
    let mut msg = b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1".to_vec();
    msg.extend([0xff; 2000]);
    let files: [(&str, Vec<u8>); 10] = [("flipped.pdf", flipped), ("half.pdf", good[..good.len() / 2].to_vec()), ("huge.png", huge_png), ("huge.tif", huge_tif), ("own parent.pdf", own), ("script.pdf", script), ("CON.pdf .eml", mail), ("deep.eml", deep), ("junk.msg", msg), ("empty.png", vec![])];
    for (n, b) in &files {
        std::fs::write(from.join(n), b).unwrap();
        let v = d.a.add_file(&from.join(n), &Origin { kind: "file", ..Default::default() }, &NO);
        println!("{n}: {v:?}");
        assert_eq!(&std::fs::read(from.join(n)).unwrap(), b, "{n} was altered");
    }
    d.read();
    let mut found = vec![];
    all_files(&d.a.root, &mut found);
    assert!(found.iter().any(|p| p.to_string_lossy().contains("escaped")), "the attachment is kept, inside the archive");
    let mut beside: Vec<String> = std::fs::read_dir(d.dir.path()).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).filter(|n| !n.starts_with("cat.db")).collect();
    beside.sort();
    assert_eq!(beside, ["archive", "from"]);
    // And the reader still works afterwards.
    let ok = d.add(&fixtures().join("scan-deu.pdf"));
    d.read();
    assert_eq!(d.a.rows(&[ok], "").unwrap()[0].reading, "done");
    assert!(d.a.search("\"'; DROP TABLE docs; -- *\" OR NEAR( from:\" over:x", Some("any"), "best").is_ok());
    assert!(d.a.rows(&[ok], "").is_ok());
}
