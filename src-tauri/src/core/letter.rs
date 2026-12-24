// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
//! First drafts of the short letters that follow from a finding. The person always reads and edits them.
use super::parse::parse_iso;
use serde::{Deserialize, Serialize};

pub const LANGUAGES: &[(&str, &str)] = &[("eng", "English"), ("deu", "Deutsch"), ("fra", "Français"), ("spa", "Español")];

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Fill {
    /// `ask` for a missing paper, `cancel` a contract, `query` an amount.
    pub about: String,
    pub language: String,
    /// Name and address of the person, one part per line.
    pub from: String,
    pub to: String,
    pub reference: Option<String>,
    /// What it is about: "Bank statement", "Lodger agreement".
    pub what: String,
    /// The day of the missing paper, the end of the contract or the day of the payment.
    pub date: String,
    pub charged: Option<String>,
    pub expected: Option<String>,
    pub today: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Draft {
    pub subject: String,
    pub text: String,
}

fn month_name(lang: &str, m: u8) -> &'static str {
    let all: [&str; 12] = match lang {
        "deu" => ["Januar", "Februar", "März", "April", "Mai", "Juni", "Juli", "August", "September", "Oktober", "November", "Dezember"],
        "fra" => ["janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août", "septembre", "octobre", "novembre", "décembre"],
        "spa" => ["enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre", "octubre", "noviembre", "diciembre"],
        _ => ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"],
    };
    all[usize::from(m.clamp(1, 12)) - 1]
}

fn day(lang: &str, iso: &str) -> String {
    let Some(d) = parse_iso(iso) else { return iso.to_string() };
    let m = month_name(lang, u8::from(d.month()));
    match lang {
        "deu" => format!("{}. {m} {}", d.day(), d.year()),
        "fra" => format!("{}{} {m} {}", d.day(), if d.day() == 1 { "er" } else { "" }, d.year()),
        "spa" => format!("{} de {m} de {}", d.day(), d.year()),
        _ => format!("{} {m} {}", d.day(), d.year()),
    }
}

fn month(lang: &str, iso: &str) -> String {
    let Some(d) = parse_iso(iso) else { return iso.to_string() };
    let m = month_name(lang, u8::from(d.month()));
    if lang == "spa" { format!("{m} de {}", d.year()) } else { format!("{m} {}", d.year()) }
}

/// The kinds of paper, for letters in other languages. A person's own type stays as it is.
fn kind(lang: &str, k: &str) -> String {
    const NAMES: &[(&str, &str, &str, &str)] = &[
        ("Bill", "Rechnung", "facture", "factura"),
        ("Invoice", "Rechnung", "facture", "factura"),
        ("Bank statement", "Kontoauszug", "relevé de compte", "extracto bancario"),
        ("Payslip", "Gehaltsabrechnung", "bulletin de paie", "nómina"),
        ("Insurance policy", "Versicherungsschein", "contrat d'assurance", "póliza de seguro"),
        ("Tax notice", "Steuerbescheid", "avis d'imposition", "notificación de impuestos"),
        ("Contract", "Vertrag", "contrat", "contrato"),
    ];
    match (NAMES.iter().find(|n| n.0 == k), lang) {
        (Some(n), "deu") => n.1.into(),
        (Some(n), "fra") => n.2.into(),
        (Some(n), "spa") => n.3.into(),
        (Some(n), _) => n.0.to_lowercase(),
        _ => k.to_string(),
    }
}

pub fn draft(f: &Fill) -> Draft {
    let l = if LANGUAGES.iter().any(|x| x.0 == f.language) { f.language.as_str() } else { "eng" };
    let what = kind(l, &f.what);
    let (d, m) = (day(l, &f.date), month(l, &f.date));
    let (charged, expected) = (f.charged.as_deref().unwrap_or("…"), f.expected.as_deref().unwrap_or("…"));
    let (hello, bye, reference) = match l {
        "deu" => ("Sehr geehrte Damen und Herren,", "Mit freundlichen Grüßen", "Kunden- oder Vertragsnummer"),
        "fra" => ("Madame, Monsieur,", "Je vous prie d'agréer, Madame, Monsieur, mes salutations distinguées.", "Référence"),
        "spa" => ("Estimados señores:", "Atentamente,", "Referencia"),
        _ => ("Dear Sir or Madam,", "Yours faithfully,", "Reference"),
    };
    let (subject, body) = match (f.about.as_str(), l) {
        ("cancel", "deu") => (format!("Kündigung: {what}"), format!("hiermit kündige ich den Vertrag fristgerecht zum {d}, ersatzweise zum nächstmöglichen Zeitpunkt.\n\nBitte bestätigen Sie mir den Eingang der Kündigung und das Datum, zu dem der Vertrag endet, schriftlich. Eine Einzugsermächtigung endet mit dem Vertrag.")),
        ("cancel", "fra") => (format!("Résiliation : {what}"), format!("Je vous informe que je souhaite résilier ce contrat au {d} ou, à défaut, à la prochaine échéance possible.\n\nJe vous remercie de me confirmer par écrit la réception de ce courrier et la date de fin du contrat.")),
        ("cancel", "spa") => (format!("Baja: {what}"), format!("Les comunico que deseo dar de baja este contrato con fecha {d} o, en su defecto, en la primera fecha posible.\n\nLes ruego que me confirmen por escrito la recepción de esta carta y la fecha en que termina el contrato.")),
        ("cancel", _) => (format!("Notice to end: {what}"), format!("I am writing to give notice that I want to end this contract on {d}, or on the earliest possible date after that.\n\nPlease confirm in writing that you have received this letter and the date on which the contract ends.")),
        ("query", "deu") => (format!("Frage zur Abbuchung vom {d}"), format!("am {d} wurden von meinem Konto {charged} abgebucht. Nach meinen Unterlagen wären es {expected}.\n\nBitte erklären Sie mir den Unterschied oder erstatten Sie den zu viel gezahlten Betrag.")),
        ("query", "fra") => (format!("Question sur le prélèvement du {d}"), format!("Le {d}, {charged} ont été débités de mon compte. D'après mes documents, le montant devrait être de {expected}.\n\nJe vous remercie de m'expliquer cette différence ou de me rembourser le trop-perçu.")),
        ("query", "spa") => (format!("Consulta sobre el cargo del {d}"), format!("El {d} se cargaron {charged} en mi cuenta. Según mis documentos, el importe debería ser de {expected}.\n\nLes ruego que me expliquen la diferencia o que me devuelvan lo cobrado de más.")),
        ("query", _) => (format!("Question about the payment on {d}"), format!("On {d}, {charged} was taken from my account. According to my papers it should have been {expected}.\n\nPlease explain the difference, or refund what was taken in excess.")),
        (_, "deu") => (format!("Bitte um Zusendung: {what}, {m}"), format!("in meinen Unterlagen fehlt dieses Dokument: {what}, {m}.\n\nBitte senden Sie mir eine Kopie zu, gern als PDF. Falls für diesen Zeitraum keines erstellt wurde, genügt eine kurze Nachricht.")),
        (_, "fra") => (format!("Demande de copie : {what}, {m}"), format!("Il me manque le document suivant : {what}, {m}.\n\nPourriez-vous m'en envoyer une copie, de préférence en PDF ? Si aucun document n'a été établi pour cette période, un court message suffit.")),
        (_, "spa") => (format!("Solicitud de copia: {what}, {m}"), format!("Me falta el siguiente documento: {what}, {m}.\n\n¿Podrían enviarme una copia, preferiblemente en PDF? Si no se emitió ninguno para ese periodo, basta con un breve mensaje.")),
        _ => (format!("Copy needed: {what}, {m}"), format!("One paper is missing from my records: the {what} for {m}.\n\nPlease send me a copy, as a PDF if you can. If none was issued for that period, a short note is enough.")),
    };
    let from = f.from.trim();
    let name = from.lines().next().unwrap_or("").trim();
    let mut text = String::new();
    for part in [from, f.to.trim(), &day(l, &f.today), &subject] {
        if !part.is_empty() {
            text.push_str(part);
            text.push_str("\n\n");
        }
    }
    if let Some(r) = f.reference.as_deref().map(str::trim).filter(|r| !r.is_empty()) {
        text = format!("{}\n{reference}: {r}\n\n", text.trim_end());
    }
    text.push_str(&format!("{hello}\n\n{body}\n\n{bye}\n\n\n{name}"));
    Draft { subject, text: text.trim_end().to_string() + "\n" }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_say_what_is_wanted() {
        let f = Fill { about: "ask".into(), language: "eng".into(), from: "Rosalind Achterberg\n14 Larkspur Lane".into(), to: "Kingsmere Savings Bank".into(), reference: Some("00128841".into()), what: "Bank statement".into(), date: "2026-10-31".into(), today: "2026-12-24".into(), ..Default::default() };
        let d = draft(&f);
        assert_eq!(d.subject, "Copy needed: bank statement, October 2026");
        assert!(d.text.starts_with("Rosalind Achterberg\n14 Larkspur Lane\n\nKingsmere Savings Bank\n\n24 December 2026\n\n"));
        assert!(d.text.contains("Reference: 00128841") && d.text.ends_with("Rosalind Achterberg\n"));
        let d = draft(&Fill { about: "cancel".into(), language: "deu".into(), date: "2027-02-20".into(), ..f.clone() });
        assert!(d.text.contains("zum 20. Februar 2027") && d.text.contains("Mit freundlichen Grüßen"));
        let d = draft(&Fill { about: "query".into(), language: "fra".into(), charged: Some("264,04 €".into()), expected: Some("254,04 €".into()), ..f.clone() });
        assert!(d.text.contains("264,04 €") && d.text.contains("254,04 €"));
        // An unknown language falls back, an unknown kind keeps its own name.
        assert!(draft(&Fill { language: "xx".into(), what: "Hunting licence".into(), ..f }).subject.contains("Hunting licence"));
    }
}
