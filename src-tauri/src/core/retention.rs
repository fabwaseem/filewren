// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
//! How long papers are usually kept. Every entry names the official page it was read from.
use super::parse;
use serde::Serialize;

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Advice {
    pub country: &'static str,
    pub kinds: &'static [&'static str],
    pub months: i32,
    /// Counted from the end of the calendar year, or from the date of the document.
    pub from_year_end: bool,
    pub text: &'static str,
    pub source: &'static str,
    pub url: &'static str,
}

/// The day the sources were last read.
pub const CHECKED: &str = "2026-12-24";

pub const COUNTRIES: &[(&str, &str)] = &[("GB", "United Kingdom"), ("US", "United States"), ("CA", "Canada"), ("DE", "Germany"), ("FR", "France")];

const TAX: &[&str] = &["Tax notice", "Payslip", "Bank statement"];
const TRADE: &[&str] = &["Invoice", "Receipt", "Bill"];

pub const ADVICE: &[Advice] = &[
    // The page gives 22 months after the tax year (5 April). The document may date from its first day, so 36 months covers it.
    Advice { country: "GB", kinds: TAX, months: 36, from_year_end: false, text: "Personal tax papers: 22 months after the end of the tax year they belong to, if the return was sent on time.", source: "GOV.UK, Keeping your pay and tax records", url: "https://www.gov.uk/keeping-your-pay-tax-records/how-long-to-keep-your-records" },
    // Five years after the 31 January deadline that follows the tax year: up to 82 months after the document.
    Advice { country: "GB", kinds: TRADE, months: 82, from_year_end: false, text: "If you are self-employed: at least 5 years after the 31 January deadline of the tax year.", source: "GOV.UK, Business records if you're self-employed", url: "https://www.gov.uk/self-employed-records/how-long-to-keep-your-records" },
    Advice { country: "US", kinds: &["Tax notice", "Payslip", "Bank statement", "Invoice", "Receipt", "Bill"], months: 54, from_year_end: false, text: "Papers behind a tax return: usually 3 years after filing it, longer in some cases (6 or 7 years).", source: "IRS, How long should I keep records?", url: "https://www.irs.gov/businesses/small-businesses-self-employed/how-long-should-i-keep-records" },
    Advice { country: "CA", kinds: &["Tax notice", "Payslip", "Bank statement", "Invoice", "Receipt", "Bill"], months: 72, from_year_end: true, text: "Tax records: 6 years from the end of the last tax year they relate to.", source: "Canada Revenue Agency, Keeping records", url: "https://www.canada.ca/en/revenue-agency/services/tax/businesses/topics/keeping-records/where-keep-your-records-long-request-permission-destroy-them-early.html" },
    Advice { country: "DE", kinds: &["Invoice", "Receipt", "Bill"], months: 96, from_year_end: true, text: "Businesses: invoices 8 years from the end of the year. Private people: 2 years for some invoices.", source: "Umsatzsteuergesetz § 14b", url: "https://www.gesetze-im-internet.de/ustg_1980/__14b.html" },
    Advice { country: "DE", kinds: &["Letter", "Tax notice", "Contract"], months: 72, from_year_end: true, text: "Businesses: letters and other papers that matter for tax, 6 years from the end of the year. Books and accounts, 10 years.", source: "Abgabenordnung § 147", url: "https://www.gesetze-im-internet.de/ao_1977/__147.html" },
    Advice { country: "FR", kinds: &["Bill", "Bank statement"], months: 60, from_year_end: false, text: "Energy, water and phone bills and bank statements: 5 years.", source: "Service-Public, Durée de conservation des papiers", url: "https://www.service-public.gouv.fr/particuliers/vosdroits/F19134" },
    Advice { country: "FR", kinds: &["Insurance policy"], months: 24, from_year_end: false, text: "Home and car insurance: 2 years after the contract ends. Life insurance: always.", source: "Service-Public, Durée de conservation des papiers", url: "https://www.service-public.gouv.fr/particuliers/vosdroits/F19134" },
    Advice { country: "FR", kinds: &["Payslip"], months: 600, from_year_end: false, text: "Payslips: until your pension has been settled.", source: "Service-Public, Durée de conservation des papiers", url: "https://www.service-public.gouv.fr/particuliers/vosdroits/F19134" },
];

pub fn advice(country: &str, kind: &str) -> Option<&'static Advice> {
    ADVICE.iter().find(|a| a.country == country && a.kinds.contains(&kind))
}

/// The day the advice runs out for a document of that date.
pub fn until(a: &Advice, date: &str) -> Option<String> {
    let mut d = parse::parse_iso(date)?;
    if a.from_year_end {
        d = parse::parse_iso(&format!("{}-12-31", d.year()))?;
    }
    Some(parse::format_iso(parse::add_months(d, a.months)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counted_the_way_the_sources_say() {
        assert_eq!(until(advice("DE", "Invoice").unwrap(), "2024-03-01").unwrap(), "2032-12-31");
        assert_eq!(until(advice("FR", "Bill").unwrap(), "2024-03-01").unwrap(), "2029-03-01");
        // 6 April 2024 is in the tax year ending 5 April 2025; 22 months later is 5 February 2027.
        assert!(until(advice("GB", "Tax notice").unwrap(), "2024-04-06").unwrap().as_str() >= "2027-02-05");
        // 6 April 2022 belongs to 2022-23; the page's example keeps it to the end of January 2029.
        assert!(until(advice("GB", "Invoice").unwrap(), "2022-04-06").unwrap().as_str() >= "2029-01-31");
        // Filed by 15 April of the next year, plus 3 years.
        assert!(until(advice("US", "Receipt").unwrap(), "2024-01-01").unwrap().as_str() >= "2028-04-15");
        assert!(advice("GB", "Letter").is_none());
        assert!(ADVICE.iter().all(|a| a.url.starts_with("https://") && COUNTRIES.iter().any(|c| c.0 == a.country)));
    }
}
