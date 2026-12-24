// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
//! Papers that come regularly: finding their rhythm, the ones that are missing and the ones that cost more.
//!
//! Pure date and money arithmetic. It only speaks up when the rhythm is clear, because a false alarm
//! about a missing letter is worse than none.
use super::parse::{add_months, format_iso, parse_iso};
use serde::Serialize;
use time::Date;

#[derive(Debug, Clone, PartialEq)]
pub struct Paper {
    pub id: i64,
    pub date: String,
    pub amount: Option<i64>,
    pub currency: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Slot {
    /// When the paper is, or when it should have been.
    pub date: String,
    /// Papers that arrived for it. None means it is missing.
    pub docs: Vec<i64>,
    pub amount: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Rise {
    pub doc: i64,
    pub before: i64,
    pub was: i64,
    pub now: i64,
    /// What the difference comes to in a year.
    pub yearly: i64,
    /// Compared with the same time a year earlier, not with the paper just before.
    pub same_season: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Rhythm {
    /// Months between two papers: 1, 2, 3, 6 or 12.
    pub every: i32,
    pub slots: Vec<Slot>,
    /// When the next one is expected.
    pub next: String,
    /// The next one should have come by now.
    pub late: bool,
    /// Nothing for so long that it has probably ended.
    pub ended: bool,
    pub rise: Option<Rise>,
    /// The last twelve months, and the twelve before, if both are complete.
    pub year: Option<i64>,
    pub year_before: Option<i64>,
    pub currency: String,
    /// 0 to 1.
    pub sure: f32,
}

/// Months, days a paper may stray from its day, days to wait before calling it late.
const BEATS: &[(i32, i64, i64)] = &[(12, 45, 30), (6, 30, 25), (3, 21, 18), (2, 14, 15), (1, 10, 12)];

fn days(a: Date, b: Date) -> i64 {
    (b - a).whole_days()
}

/// How many beats lie between two dates, if they fit the beat at all.
fn beats(a: Date, b: Date, every: i32, stray: i64) -> Option<i32> {
    let about = (days(a, b) as f64 / (f64::from(every) * 30.4375)).round() as i32;
    (about >= 1 && days(add_months(a, about * every), b).abs() <= stray).then_some(about)
}

pub fn rhythm(papers: &[Paper], today: &str) -> Option<Rhythm> {
    let today = parse_iso(today)?;
    let mut v: Vec<(Date, &Paper)> = papers.iter().filter_map(|p| Some((parse_iso(&p.date)?, p))).filter(|p| p.0 <= super::parse::add_days(today, 45)).collect();
    v.sort_by_key(|p| (p.0, p.1.id));
    // A corrected bill a few days after the first one belongs to the same occasion.
    let mut on: Vec<(Date, Vec<&Paper>)> = Vec::new();
    for (d, p) in v {
        match on.last_mut() {
            Some((first, ps)) if days(*first, d) <= 9 => ps.push(p),
            _ => on.push((d, vec![p])),
        }
    }
    on_beat(&on, papers, today).or_else(|| {
        // A reminder or a corrected bill in between does not end a rhythm. One such paper is
        // passed over if at least four others keep time without it.
        (on.len() >= 5).then(|| (0..on.len()).rev().find_map(|i| {
            let mut rest = on.clone();
            rest.remove(i);
            on_beat(&rest, papers, today)
        }))?
    })
}

fn on_beat(on: &[(Date, Vec<&Paper>)], papers: &[Paper], today: Date) -> Option<Rhythm> {
    for &(every, stray, grace) in BEATS {
        let gaps: Vec<Option<i32>> = on.windows(2).map(|w| beats(w[0].0, w[1].0, every, stray)).collect();
        let fit = gaps.iter().flatten().count();
        let single = gaps.iter().flatten().filter(|k| **k == 1).count();
        // Two yearly papers are the least that makes a rhythm; anything quicker needs three.
        let enough = if every == 12 { fit >= 1 } else { fit >= 2 };
        if !enough || fit != gaps.len() || single * 5 < fit * 3 {
            continue;
        }
        let mut slots: Vec<Slot> = Vec::new();
        for (i, (d, ps)) in on.iter().enumerate() {
            // The last word counts: a corrected bill replaces the first.
            slots.push(Slot { date: format_iso(*d), docs: ps.iter().map(|p| p.id).collect(), amount: ps.iter().rev().find_map(|p| p.amount) });
            for n in 1..gaps.get(i).copied().flatten().unwrap_or(1) {
                slots.push(Slot { date: format_iso(add_months(*d, n * every)), docs: vec![], amount: None });
            }
        }
        // The usual day, so one late letter does not push all later ones back.
        let last = on.last()?.0;
        let next = add_months(last, every);
        let wait = days(next, today);
        let ended = wait > i64::from(every) * 61 + grace;
        let currency = on.last()?.1.last()?.currency.clone();
        let gone = slots.iter().filter(|s| s.docs.is_empty()).count();
        let off = on.windows(2).zip(&gaps).filter_map(|(w, k)| Some(days(add_months(w[0].0, (*k)? * every), w[1].0).abs())).max().unwrap_or(0) as f32 / stray as f32;
        let sure = (0.55 + 0.09 * (fit.min(5) as f32) - 0.15 * off - 0.06 * gone as f32).clamp(0.3, 0.97);
        let mut r = Rhythm { every, next: format_iso(next), late: wait > grace && !ended, ended, rise: None, year: None, year_before: None, currency, sure, slots };
        r.rise = rise(&r, papers);
        (r.year, r.year_before) = years(&r);
        return Some(r);
    }
    None
}

/// The latest amount against what it used to be. Bills that go up and down with use are compared with
/// the same season a year earlier; steady ones with the amount before.
fn rise(r: &Rhythm, papers: &[Paper]) -> Option<Rise> {
    let paid: Vec<&Slot> = r.slots.iter().filter(|s| s.amount.is_some_and(|a| a > 0)).collect();
    let (last, before) = paid.split_last()?;
    let now = last.amount?;
    let same = |s: &Slot| s.docs.last().and_then(|d| papers.iter().find(|p| p.id == *d)).is_some_and(|p| p.currency == r.currency);
    if before.is_empty() || !same(last) {
        return None;
    }
    let per_year = i64::from(12 / r.every);
    let tail: Vec<i64> = before.iter().rev().take(3).filter_map(|s| s.amount).collect();
    let steady = r.every == 12 || (tail.len() >= 2 && tail.iter().max()? - tail.iter().min()? <= tail[0] / 50);
    let day = parse_iso(&last.date)?;
    let (old, season) = if steady {
        (*before.last()?, false)
    } else {
        // Bills by use: only the same month a year earlier is a fair comparison.
        let then = add_months(day, -12);
        (*before.iter().find(|s| parse_iso(&s.date).is_some_and(|d| days(d, then).abs() <= 25))?, true)
    };
    let was = old.amount?;
    let more = now - was;
    // Three in a hundred on a steady price, fifteen on one that varies, and never over pennies.
    let least = if season { was * 15 / 100 } else { was * 3 / 100 };
    (same(old) && more > least.max(100)).then(|| Rise { doc: *last.docs.last().unwrap_or(&0), before: *old.docs.last().unwrap_or(&0), was, now, yearly: more * per_year, same_season: season })
}

fn years(r: &Rhythm) -> (Option<i64>, Option<i64>) {
    let n = (12 / r.every) as usize;
    let sum = |part: &[Slot]| -> Option<i64> { (part.len() == n).then(|| part.iter().map(|s| s.amount).sum::<Option<i64>>()).flatten() };
    let len = r.slots.len();
    let year = len.checked_sub(n).and_then(|a| sum(&r.slots[a..]));
    let before = len.checked_sub(n * 2).and_then(|a| sum(&r.slots[a..len - n]));
    (year, before)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(v: &[(&str, i64)]) -> Vec<Paper> {
        v.iter().enumerate().map(|(i, (d, a))| Paper { id: i as i64 + 1, date: d.to_string(), amount: Some(*a), currency: "GBP".into() }).collect()
    }
    fn missing(r: &Rhythm) -> Vec<&str> {
        r.slots.iter().filter(|s| s.docs.is_empty()).map(|s| s.date.as_str()).collect()
    }

    #[test]
    fn a_skipped_month_is_found() {
        let r = rhythm(&p(&[("2026-07-31", 0), ("2026-08-31", 0), ("2026-09-30", 0), ("2026-11-30", 0)]), "2026-12-10").unwrap();
        assert_eq!((r.every, r.late), (1, false));
        assert_eq!(missing(&r), ["2026-10-30"]);
        assert_eq!(r.next, "2026-12-30");
    }

    #[test]
    fn month_ends_and_weekends_do_not_confuse_it() {
        let r = rhythm(&p(&[("2026-01-30", 0), ("2026-02-27", 0), ("2026-04-01", 0), ("2026-04-30", 0), ("2026-05-29", 0)]), "2026-06-20").unwrap();
        assert_eq!(r.every, 1);
        assert!(missing(&r).is_empty() && !r.late);
    }

    #[test]
    fn late_then_ended() {
        let v = p(&[("2026-01-14", 6420), ("2026-04-14", 7115), ("2026-07-14", 4388)]);
        assert!(!rhythm(&v, "2026-10-20").unwrap().late);
        assert!(rhythm(&v, "2026-11-05").unwrap().late);
        let r = rhythm(&v, "2027-09-01").unwrap();
        assert!(r.ended && !r.late);
    }

    #[test]
    fn irregular_papers_are_left_alone() {
        assert!(rhythm(&p(&[("2026-01-03", 1), ("2026-01-29", 1), ("2026-05-11", 1), ("2026-06-01", 1), ("2026-12-02", 1)]), "2026-12-20").is_none());
        assert!(rhythm(&p(&[("2026-01-03", 1), ("2026-02-03", 1)]), "2026-02-20").is_none());
        assert!(rhythm(&p(&[("2026-01-03", 1)]), "2026-02-20").is_none());
        assert!(rhythm(&[], "2026-02-20").is_none());
    }

    #[test]
    fn one_extra_paper_does_not_end_a_rhythm() {
        let r = rhythm(&p(&[("2026-01-14", 6420), ("2026-04-14", 7115), ("2026-07-14", 4388), ("2026-10-14", 5872), ("2026-12-14", 6752)]), "2026-12-24").unwrap();
        assert_eq!((r.every, r.next.as_str(), r.slots.len()), (3, "2027-01-14", 4));
        assert!(missing(&r).is_empty());
    }

    #[test]
    fn a_dearer_policy() {
        let r = rhythm(&p(&[("2025-02-09", 27490), ("2026-02-08", 31840)]), "2026-12-24").unwrap();
        assert_eq!(r.every, 12);
        let x = r.rise.unwrap();
        assert_eq!((x.was, x.now, x.yearly, x.same_season), (27490, 31840, 4350, false));
        assert_eq!((r.year, r.year_before), (Some(31840), Some(27490)));
    }

    #[test]
    fn a_steady_price_that_jumps_counts_for_the_whole_year() {
        let r = rhythm(&p(&[("2026-01-05", 2900), ("2026-02-05", 2900), ("2026-03-05", 2900), ("2026-04-05", 3150)]), "2026-04-20").unwrap();
        assert_eq!(r.rise.unwrap().yearly, 3000);
    }

    #[test]
    fn use_goes_up_and_down_without_alarm() {
        // Winter costs more than autumn, but no more than last winter.
        let r = rhythm(&p(&[("2025-01-14", 9000), ("2025-04-14", 7100), ("2025-07-14", 4300), ("2025-10-14", 5800), ("2026-01-14", 9400)]), "2026-02-01").unwrap();
        assert_eq!((r.every, r.rise), (3, None));
        let r = rhythm(&p(&[("2025-01-14", 9000), ("2025-04-14", 7100), ("2025-07-14", 4300), ("2025-10-14", 5800), ("2026-01-14", 12900)]), "2026-02-01").unwrap();
        assert!(r.rise.is_some_and(|x| x.same_season && x.was == 9000));
        // Without last year there is nothing fair to compare with.
        assert_eq!(rhythm(&p(&[("2026-01-14", 6420), ("2026-04-14", 7115), ("2026-07-14", 4388), ("2026-10-14", 9872)]), "2026-11-01").unwrap().rise, None);
    }

    #[test]
    fn a_corrected_bill_replaces_the_first() {
        let r = rhythm(&p(&[("2026-01-05", 2900), ("2026-02-05", 2900), ("2026-02-09", 2950), ("2026-03-05", 2900)]), "2026-03-20").unwrap();
        assert_eq!(r.slots.len(), 3);
        assert_eq!((r.slots[1].docs.len(), r.slots[1].amount), (2, Some(2950)));
    }
}
