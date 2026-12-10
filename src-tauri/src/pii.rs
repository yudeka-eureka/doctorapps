use std::sync::OnceLock;

use regex::Regex;

use crate::models::{RedactionItem, ScrubResult};

const PLACEHOLDER_NAME: &str = "[PATIENT_NAME]";
const PLACEHOLDER_NATIONAL_ID: &str = "[NATIONAL_ID]";
const PLACEHOLDER_MRN: &str = "[PATIENT_MRN]";
const PLACEHOLDER_DOB: &str = "[DOB]";
const PLACEHOLDER_ADDRESS: &str = "[ADDRESS]";
const PLACEHOLDER_EMAIL: &str = "[EMAIL]";
const PLACEHOLDER_PHONE: &str = "[PHONE]";

const KNOWN_PLACEHOLDERS: [&str; 7] = [
    PLACEHOLDER_NAME,
    PLACEHOLDER_NATIONAL_ID,
    PLACEHOLDER_MRN,
    PLACEHOLDER_DOB,
    PLACEHOLDER_ADDRESS,
    PLACEHOLDER_EMAIL,
    PLACEHOLDER_PHONE,
];

#[derive(Default)]
struct RedactionTracker {
    items: Vec<RedactionItem>,
}

impl RedactionTracker {
    fn record(&mut self, category: &str, original: &str, placeholder: &str) {
        let trimmed = original.trim();
        if trimmed.is_empty() || is_placeholder_token(trimmed) {
            return;
        }
        if let Some(existing) = self
            .items
            .iter_mut()
            .find(|item| item.placeholder == placeholder && item.original == trimmed)
        {
            existing.count += 1;
        } else {
            self.items.push(RedactionItem {
                category: category.to_string(),
                original: trimmed.to_string(),
                placeholder: placeholder.to_string(),
                count: 1,
            });
        }
    }
}

fn is_placeholder_token(s: &str) -> bool {
    let t = s.trim();
    KNOWN_PLACEHOLDERS.contains(&t)
        || (t.starts_with('[')
            && t.ends_with(']')
            && t.len() >= 4
            && t[1..t.len() - 1]
                .chars()
                .all(|c| c.is_ascii_uppercase() || c == '_'))
}

fn overlaps_existing_placeholder(text: &str, start: usize, end: usize) -> bool {
    let before = text[..start].rfind('[');
    if let Some(open_idx) = before {
        if let Some(rel_close) = text[open_idx..].find(']') {
            let close_idx = open_idx + rel_close + 1;
            if close_idx > start && is_placeholder_token(&text[open_idx..close_idx]) {
                return true;
            }
        }
    }
    KNOWN_PLACEHOLDERS
        .iter()
        .any(|ph| text[start..end].contains(ph))
}

fn preceding_word(text: &str, match_start: usize) -> Option<&str> {
    let prefix = text[..match_start].trim_end_matches(|c: char| c.is_whitespace() || c == '/');
    let word_start = prefix
        .rfind(|c: char| !c.is_alphanumeric() && c != '-')
        .map(|idx| idx + 1)
        .unwrap_or(0);
    let word = &prefix[word_start..];
    if word.is_empty() {
        None
    } else {
        Some(word)
    }
}

/// Scrubs PII and PHI identifiers from `text` prior to sending prompts or extracted
/// lab documents to an external subscription AI CLI.
pub fn scrub_pii(text: &str) -> ScrubResult {
    if text.is_empty() {
        return ScrubResult {
            scrubbed_text: String::new(),
            items: Vec::new(),
            has_pii: false,
        };
    }

    let mut tracker = RedactionTracker::default();
    let mut discovered_names: Vec<String> = Vec::new();
    let mut working = text.to_string();

    // 1. Email addresses -> [EMAIL] (run first so "Email Address: x@y.com" is never tagged as [ADDRESS]).
    working = scrub_emails(&working, &mut tracker);

    // 2. National IDs (Indonesian 16-digit NIK & US SSN) -> [NATIONAL_ID].
    working = scrub_national_ids(&working, &mut tracker);

    // 3. Hospital MRN / Patient ID / No. RM -> [PATIENT_MRN].
    working = scrub_mrns(&working, &mut tracker);

    // 4. Date of Birth / Tgl. Lahir -> [DOB].
    working = scrub_dob(&working, &mut tracker);

    // 5. Physical / Residential Address / Alamat -> [ADDRESS].
    working = scrub_addresses(&working, &mut tracker);

    // 6. Phone / Mobile / Telp / HP numbers -> [PHONE].
    working = scrub_phones(&working, &mut tracker);

    // 7. Patient Full Names (labeled headers, salutations, and repeated body occurrences) -> [PATIENT_NAME].
    working = scrub_labeled_names(&working, &mut tracker, &mut discovered_names);
    working = scrub_salutation_names(&working, &mut tracker, &mut discovered_names);
    working = scrub_discovered_name_mentions(&working, &mut tracker, &discovered_names);

    let has_pii = !tracker.items.is_empty();
    ScrubResult {
        scrubbed_text: working,
        items: tracker.items,
        has_pii,
    }
}

fn scrub_emails(input: &str, tracker: &mut RedactionTracker) -> String {
    static EMAIL_RE: OnceLock<Regex> = OnceLock::new();
    let re = EMAIL_RE.get_or_init(|| {
        Regex::new(r"\b[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}\b").expect("EMAIL_RE")
    });

    replace_whole_matches(input, re, "Email", PLACEHOLDER_EMAIL, tracker, |_, _| true)
}

fn scrub_national_ids(input: &str, tracker: &mut RedactionTracker) -> String {
    static LABELED_NID_RE: OnceLock<Regex> = OnceLock::new();
    static BARE_NID_RE: OnceLock<Regex> = OnceLock::new();

    let labeled_re = LABELED_NID_RE.get_or_init(|| {
        Regex::new(
            r"(?i)\b((?:NIK|No\.?\s*NIK|No\.?\s*KTP|KTP|SSN|Social\s+Security(?:\s+No\.?|\s+Number)?)\s*[:#-]\s*)(\d{3}-\d{2}-\d{4}|\d{16}|\d{4}[\s-]\d{4}[\s-]\d{4}[\s-]\d{4})\b",
        )
        .expect("LABELED_NID_RE")
    });

    let bare_re = BARE_NID_RE.get_or_init(|| {
        Regex::new(r"\b(?:\d{16}|\d{3}-\d{2}-\d{4})\b").expect("BARE_NID_RE")
    });

    let after_labeled = replace_labeled_matches(
        input,
        labeled_re,
        "National ID",
        PLACEHOLDER_NATIONAL_ID,
        tracker,
        |_, _, val| val.to_string(),
    );

    replace_whole_matches(
        &after_labeled,
        bare_re,
        "National ID",
        PLACEHOLDER_NATIONAL_ID,
        tracker,
        |_, _| true,
    )
}

fn scrub_mrns(input: &str, tracker: &mut RedactionTracker) -> String {
    static LABELED_COLON_MRN_RE: OnceLock<Regex> = OnceLock::new();
    static LABELED_SPACE_MRN_RE: OnceLock<Regex> = OnceLock::new();
    static TOKEN_MRN_RE: OnceLock<Regex> = OnceLock::new();

    let colon_re = LABELED_COLON_MRN_RE.get_or_init(|| {
        Regex::new(
            r"(?i)\b((?:MRN|No\.?\s*RM|No\.?\s*Rekam\s*Medis|Rekam\s*Medis|Patient\s*ID|ID\s*Pasien|Med(?:ical)?\s*Rec(?:ord)?(?:\s*No\.?)?|Reg(?:istration)?\.?\s*No\.?|No\.?\s*Reg(?:istrasi)?)\s*[:#]\s*)([A-Z0-9][A-Z0-9/_-]{1,31})\b",
        )
        .expect("LABELED_COLON_MRN_RE")
    });

    let space_re = LABELED_SPACE_MRN_RE.get_or_init(|| {
        Regex::new(
            r"(?i)\b((?:MRN|No\.?\s*RM|No\.?\s*Rekam\s*Medis|Patient\s*ID|ID\s*Pasien|Med(?:ical)?\s*Rec(?:ord)?|Reg\.?\s*No\.?)\s+)([A-Z0-9-]*\d[A-Z0-9/_-]*)\b",
        )
        .expect("LABELED_SPACE_MRN_RE")
    });

    let token_re = TOKEN_MRN_RE.get_or_init(|| {
        Regex::new(r"(?i)\b(?:MRN|RM)-[A-Z0-9-]*\d[A-Z0-9-]*\b").expect("TOKEN_MRN_RE")
    });

    let step1 = replace_labeled_matches(
        input,
        colon_re,
        "Medical Record Number",
        PLACEHOLDER_MRN,
        tracker,
        |_, _, val| val.to_string(),
    );

    let step2 = replace_labeled_matches(
        &step1,
        space_re,
        "Medical Record Number",
        PLACEHOLDER_MRN,
        tracker,
        |_, _, val| val.to_string(),
    );

    replace_whole_matches(
        &step2,
        token_re,
        "Medical Record Number",
        PLACEHOLDER_MRN,
        tracker,
        |_, _| true,
    )
}

fn scrub_dob(input: &str, tracker: &mut RedactionTracker) -> String {
    static DOB_RE: OnceLock<Regex> = OnceLock::new();
    static YEAR_COMMA_RE: OnceLock<Regex> = OnceLock::new();
    static NEXT_FIELD_RE: OnceLock<Regex> = OnceLock::new();

    let re = DOB_RE.get_or_init(|| {
        Regex::new(
            r"(?i)\b((?:DOB|Date\s+of\s+Birth|Birth\s*Date|Tempat\s*[/,]\s*Tgl\.?\s*Lahir|TTL|Tgl\.?\s*Lahir|Tanggal\s+Lahir)\s*[:#-]?\s*)([^\n;|]+)",
        )
        .expect("DOB_RE")
    });

    let year_comma_re =
        YEAR_COMMA_RE.get_or_init(|| Regex::new(r"^\s*\d{4}\b").expect("YEAR_COMMA_RE"));
    let next_field_re = NEXT_FIELD_RE.get_or_init(|| {
        Regex::new(
            r"(?i)^\s*(?:Sex|Gender|Jenis\s+Kelamin|JK|Age|Umur|Usia|MRN|No\.?\s*RM|NIK|SSN|Address|Alamat|Phone|Telp|HP|Email)\b",
        )
        .expect("NEXT_FIELD_RE")
    });

    replace_labeled_matches(
        input,
        re,
        "Date of Birth",
        PLACEHOLDER_DOB,
        tracker,
        |_, (_, prefix), raw_val| {
            let mut val = truncate_at_column_break(raw_val);
            let is_ttl = prefix.to_ascii_lowercase().contains("ttl")
                || prefix.to_ascii_lowercase().contains("tempat");

            if let Some(comma_idx) = val.find(',') {
                let after = &val[comma_idx + 1..];
                if next_field_re.is_match(after) || (!is_ttl && !year_comma_re.is_match(after)) {
                    val = &val[..comma_idx];
                }
            }

            val.trim_end().to_string()
        },
    )
}

fn scrub_addresses(input: &str, tracker: &mut RedactionTracker) -> String {
    static ADDR_RE: OnceLock<Regex> = OnceLock::new();
    let re = ADDR_RE.get_or_init(|| {
        Regex::new(
            r"(?i)\b((?:Patient\s+Address|Home\s+Address|Residential\s+Address|Billing\s+Address|Address|Alamat\s+Pasien|Alamat\s+Lengkap|Alamat\s+Rumah|Alamat)\s*[:#-]\s*)([^\n|]+)",
        )
        .expect("ADDR_RE")
    });

    replace_labeled_matches(
        input,
        re,
        "Address",
        PLACEHOLDER_ADDRESS,
        tracker,
        |full_text, match_start_and_prefix, raw_val| {
            let (match_start, _prefix) = match_start_and_prefix;
            if let Some(prev) = preceding_word(full_text, match_start) {
                let prev_lower = prev.to_ascii_lowercase();
                if matches!(
                    prev_lower.as_str(),
                    "email" | "e-mail" | "ip" | "mac" | "web" | "url"
                ) {
                    return String::new();
                }
            }

            let clipped = truncate_at_inline_label_after_spaces(raw_val).trim_end();
            if is_placeholder_token(clipped) {
                String::new()
            } else {
                clipped.to_string()
            }
        },
    )
}

fn scrub_phones(input: &str, tracker: &mut RedactionTracker) -> String {
    static LABELED_PHONE_RE: OnceLock<Regex> = OnceLock::new();
    static BARE_PHONE_RE: OnceLock<Regex> = OnceLock::new();

    let labeled_re = LABELED_PHONE_RE.get_or_init(|| {
        Regex::new(
            r"(?i)\b((?:Phone(?:\s*Number|\s*No\.?)?|Telp\.?|Telepon|No\.?\s*Telp\.?|No\.?\s*HP|Handphone|HP|Mobile|WhatsApp|WA)\s*[:#-]\s*)(\+?[0-9()][0-9()\s.-]{5,20}[0-9])",
        )
        .expect("LABELED_PHONE_RE")
    });

    let bare_re = BARE_PHONE_RE.get_or_init(|| {
        Regex::new(
            r"(?:\+\d{1,3}[\s.-]?(?:\(\d{1,4}\)[\s.-]?)?\d{2,4}[\s.-]?\d{3,4}[\s.-]?\d{3,5}\b|\(0\d{2,3}\)\s*\d{3,4}[\s.-]?\d{3,5}\b|\b08\d{1,3}[\s.-]?\d{3,4}[\s.-]?\d{3,5}\b|\b08\d{8,11}\b|\(\d{3}\)[\s.-]?\d{3}[\s.-]?\d{4}\b|\b\d{3}-\d{3}-\d{4}\b)",
        )
        .expect("BARE_PHONE_RE")
    });

    let step1 = replace_labeled_matches(
        input,
        labeled_re,
        "Phone",
        PLACEHOLDER_PHONE,
        tracker,
        |_, _, raw_val| {
            let trimmed = truncate_at_column_break(raw_val).trim();
            let digits = trimmed.chars().filter(|c| c.is_ascii_digit()).count();
            if (7..=15).contains(&digits) {
                trimmed.to_string()
            } else {
                String::new()
            }
        },
    );

    replace_whole_matches(
        &step1,
        bare_re,
        "Phone",
        PLACEHOLDER_PHONE,
        tracker,
        |text, m| {
            let digits = m.as_str().chars().filter(|c| c.is_ascii_digit()).count();
            if !(7..=15).contains(&digits) {
                return false;
            }
            // Ensure '+' or '(' isn't attached immediately to a preceding word/digit (e.g. "Ref+12...").
            if m.start() > 0 {
                if let Some(prev_ch) = text[..m.start()].chars().next_back() {
                    if prev_ch.is_alphanumeric() {
                        return false;
                    }
                }
            }
            true
        },
    )
}

fn scrub_labeled_names(
    input: &str,
    tracker: &mut RedactionTracker,
    discovered_names: &mut Vec<String>,
) -> String {
    static LABELED_NAME_RE: OnceLock<Regex> = OnceLock::new();
    let re = LABELED_NAME_RE.get_or_init(|| {
        Regex::new(
            r"(?i)\b((?:Patient\s*Name|Patient's\s*Name|Full\s*Name|Nama\s*Pasien|Nama\s*Lengkap|Patient|Pasien|Name|Nama)\s*[:#-]\s*)([^\n,;|]+)",
        )
        .expect("LABELED_NAME_RE")
    });

    const NON_PATIENT_MODIFIERS: &[&str] = &[
        "test",
        "exam",
        "examination",
        "panel",
        "assay",
        "biomarker",
        "lab",
        "laboratory",
        "hospital",
        "clinic",
        "facility",
        "drug",
        "medication",
        "medicine",
        "brand",
        "generic",
        "file",
        "document",
        "doctor",
        "physician",
        "provider",
        "sakit",
        "rs",
        "klinik",
        "obat",
        "pemeriksaan",
    ];

    replace_labeled_matches(
        input,
        re,
        "Patient Name",
        PLACEHOLDER_NAME,
        tracker,
        |full_text, (match_start, _prefix), raw_val| {
            if let Some(prev) = preceding_word(full_text, match_start) {
                if NON_PATIENT_MODIFIERS.contains(&prev.to_ascii_lowercase().as_str()) {
                    return String::new();
                }
            }

            let candidate = clean_extracted_name(raw_val);
            if is_plausible_person_name(candidate) {
                register_discovered_name(discovered_names, candidate);
                candidate.to_string()
            } else {
                String::new()
            }
        },
    )
}

fn scrub_salutation_names(
    input: &str,
    tracker: &mut RedactionTracker,
    discovered_names: &mut Vec<String>,
) -> String {
    static SALUTATION_RE: OnceLock<Regex> = OnceLock::new();
    let re = SALUTATION_RE.get_or_init(|| {
        Regex::new(
            r"\b(?:Tn\.|Ny\.|Nn\.|Sdr\.|Sdri\.|Bpk\.?|Ibu|Mr\.?|Mrs\.?|Ms\.?|Miss)\s+[A-Z][a-zA-Z'’-]{1,24}(?:\s+[A-Z][a-zA-Z'’-]{1,24}){0,3}\b",
        )
        .expect("SALUTATION_RE")
    });

    let mut out = String::with_capacity(input.len());
    let mut last_end = 0;

    for m in re.find_iter(input) {
        if overlaps_existing_placeholder(input, m.start(), m.end()) {
            continue;
        }
        let cleaned = trim_trailing_field_keyword(m.as_str());
        if !is_plausible_person_name(cleaned) {
            continue;
        }

        let actual_end = m.start() + cleaned.len();
        out.push_str(&input[last_end..m.start()]);
        out.push_str(PLACEHOLDER_NAME);
        tracker.record("Patient Name", cleaned, PLACEHOLDER_NAME);
        register_discovered_name(discovered_names, cleaned);
        last_end = actual_end;
    }

    out.push_str(&input[last_end..]);
    out
}

fn scrub_discovered_name_mentions(
    input: &str,
    tracker: &mut RedactionTracker,
    discovered_names: &[String],
) -> String {
    if discovered_names.is_empty() {
        return input.to_string();
    }

    // Sort longest names first so full names match before shorter sub-names.
    let mut sorted = discovered_names.to_vec();
    sorted.sort_by_key(|b| std::cmp::Reverse(b.len()));
    sorted.dedup();

    let mut working = input.to_string();
    for name in sorted {
        let word_count = name.split_whitespace().count();
        if name.len() < 4 || (word_count < 2 && name.len() < 6) {
            continue;
        }
        let pattern = format!(r"\b{}\b", regex::escape(&name));
        let Ok(re) = Regex::new(&pattern) else {
            continue;
        };
        working = replace_whole_matches(
            &working,
            &re,
            "Patient Name",
            PLACEHOLDER_NAME,
            tracker,
            |_, _| true,
        );
    }

    working
}

fn register_discovered_name(discovered: &mut Vec<String>, raw_name: &str) {
    let trimmed = raw_name.trim();
    if trimmed.is_empty() {
        return;
    }
    if !discovered.iter().any(|n| n == trimmed) {
        discovered.push(trimmed.to_string());
    }

    // Also strip leading salutation so subsequent bare mentions (e.g. "Budi Santoso") are caught.
    static STRIP_SALUTATION_RE: OnceLock<Regex> = OnceLock::new();
    let re = STRIP_SALUTATION_RE.get_or_init(|| {
        Regex::new(r"(?i)^(?:Tn|Ny|Nn|Sdr|Sdri|Bpk|Ibu|Mr|Mrs|Ms|Miss)\.?\s+").expect("STRIP_SAL")
    });
    let bare = re.replace(trimmed, "").trim().to_string();
    if bare.len() >= 4 && !discovered.iter().any(|n| n == &bare) {
        discovered.push(bare);
    }
}

fn clean_extracted_name(raw_val: &str) -> &str {
    let mut s = truncate_at_column_break(raw_val);
    if let Some(bracket_idx) = s.find('[') {
        s = &s[..bracket_idx];
    }
    if let Some(paren_idx) = s.find('(') {
        s = &s[..paren_idx];
    }
    trim_trailing_field_keyword(s.trim())
}

fn trim_trailing_field_keyword(s: &str) -> &str {
    static INLINE_FIELD_RE: OnceLock<Regex> = OnceLock::new();
    let re = INLINE_FIELD_RE.get_or_init(|| {
        Regex::new(
            r"(?i)\s+(?:DOB|Date\s+of\s+Birth|Tgl\.?|Tanggal|TTL|NIK|SSN|MRN|No\.?|Patient\s+ID|Sex|Gender|Jenis\s+Kelamin|JK|Age|Umur|Usia|Address|Alamat|Phone|Telp\.?|HP|Email)\b.*$",
        )
        .expect("INLINE_FIELD_RE")
    });

    if let Some(m) = re.find(s) {
        s[..m.start()].trim_end()
    } else {
        s.trim_end()
    }
}

fn is_plausible_person_name(s: &str) -> bool {
    let t = s.trim();
    if t.len() < 2 || t.len() > 64 || is_placeholder_token(t) {
        return false;
    }
    let words: Vec<&str> = t.split_whitespace().collect();
    if words.is_empty() || words.len() > 6 {
        return false;
    }
    let alpha_count = t.chars().filter(|c| c.is_alphabetic()).count();
    let digit_count = t.chars().filter(|c| c.is_ascii_digit()).count();
    alpha_count >= 2 && digit_count == 0
}

fn truncate_at_column_break(s: &str) -> &str {
    let mut end = s.len();
    if let Some(tab_idx) = s.find('\t') {
        end = end.min(tab_idx);
    }
    if let Some(two_spaces) = s.find("  ") {
        end = end.min(two_spaces);
    }
    &s[..end]
}

fn truncate_at_inline_label_after_spaces(s: &str) -> &str {
    if let Some(tab_idx) = s.find('\t') {
        return &s[..tab_idx];
    }
    if let Some(two_spaces) = s.find("  ") {
        let rest = s[two_spaces..].trim_start();
        if rest.contains(':') {
            return &s[..two_spaces];
        }
    }
    s
}

fn replace_whole_matches<F>(
    input: &str,
    re: &Regex,
    category: &str,
    placeholder: &str,
    tracker: &mut RedactionTracker,
    allow_fn: F,
) -> String
where
    F: Fn(&str, &regex::Match<'_>) -> bool,
{
    let mut out = String::with_capacity(input.len());
    let mut last_end = 0;

    for m in re.find_iter(input) {
        if overlaps_existing_placeholder(input, m.start(), m.end()) {
            continue;
        }
        if is_placeholder_token(m.as_str()) || !allow_fn(input, &m) {
            continue;
        }

        out.push_str(&input[last_end..m.start()]);
        out.push_str(placeholder);
        tracker.record(category, m.as_str(), placeholder);
        last_end = m.end();
    }

    out.push_str(&input[last_end..]);
    out
}

fn replace_labeled_matches<F>(
    input: &str,
    re: &Regex,
    category: &str,
    placeholder: &str,
    tracker: &mut RedactionTracker,
    mut extract_value: F,
) -> String
where
    F: FnMut(&str, (usize, &str), &str) -> String,
{
    let mut out = String::with_capacity(input.len());
    let mut last_end = 0;

    for caps in re.captures_iter(input) {
        let Some(full) = caps.get(0) else { continue };
        let Some(prefix_m) = caps.get(1) else {
            continue;
        };
        let Some(val_m) = caps.get(2) else { continue };

        let cleaned_val = extract_value(input, (full.start(), prefix_m.as_str()), val_m.as_str());
        if cleaned_val.is_empty() || is_placeholder_token(&cleaned_val) {
            continue;
        }

        // Only replace the cleaned value prefix inside val_m so any trailing text on the line is preserved!
        let Some(rel_offset) = val_m.as_str().find(&cleaned_val) else {
            continue;
        };
        let val_start = val_m.start() + rel_offset;
        let val_end = val_start + cleaned_val.len();

        if overlaps_existing_placeholder(input, val_start, val_end) {
            continue;
        }

        out.push_str(&input[last_end..val_start]);
        out.push_str(placeholder);
        tracker.record(category, &cleaned_val, placeholder);
        last_end = val_end;
    }

    out.push_str(&input[last_end..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrubs_indonesian_and_english_lab_report_preserving_biomarkers() {
        let raw_report = "\
LABORATORIUM KLINIK PRATAMA
Patient Name: Budi Santoso
NIK: 3174051208850003
No. RM: MRN-99281
Tgl. Lahir: 12 Agustus 1985, Jenis Kelamin: Laki-laki
Alamat: Jl. Sudirman No. 45 Jakarta Selatan
Email Address: budi.santoso@example.co.id
No. HP: +62 812-3456-7890

Test Name: Complete Metabolic & Lipid Panel
Collection Date: 2026-03-10
HbA1c: 7.8% (Ref: 4.0 - 5.6%)
LDL Cholesterol: 168 mg/dL (Ref: < 100 mg/dL)
WBC: 8,450 /uL (Ref: 4,500 - 11,000)

Catatan Klinis: Pasien Budi Santoso disarankan kontrol ulang 3 bulan.";

        let res = scrub_pii(raw_report);
        assert!(res.has_pii);

        // Verify all sensitive PII/PHI values are completely removed.
        for secret in [
            "Budi Santoso",
            "3174051208850003",
            "MRN-99281",
            "12 Agustus 1985",
            "Jl. Sudirman No. 45 Jakarta Selatan",
            "budi.santoso@example.co.id",
            "+62 812-3456-7890",
            "812-3456-7890",
        ] {
            assert!(
                !res.scrubbed_text.contains(secret),
                "Leaked PII '{secret}' in scrubbed output:\n{}",
                res.scrubbed_text
            );
        }

        // Verify expected placeholders appear.
        for placeholder in [
            "[PATIENT_NAME]",
            "[NATIONAL_ID]",
            "[PATIENT_MRN]",
            "[DOB]",
            "[ADDRESS]",
            "[EMAIL]",
            "[PHONE]",
        ] {
            assert!(
                res.scrubbed_text.contains(placeholder),
                "Missing placeholder {placeholder} in:\n{}",
                res.scrubbed_text
            );
        }

        // Verify non-PII lab values, test names, sex, and collection dates remain intact!
        assert!(res
            .scrubbed_text
            .contains("Test Name: Complete Metabolic & Lipid Panel"));
        assert!(res.scrubbed_text.contains("Jenis Kelamin: Laki-laki"));
        assert!(res.scrubbed_text.contains("Collection Date: 2026-03-10"));
        assert!(res
            .scrubbed_text
            .contains("HbA1c: 7.8% (Ref: 4.0 - 5.6%)"));
        assert!(res
            .scrubbed_text
            .contains("LDL Cholesterol: 168 mg/dL (Ref: < 100 mg/dL)"));
        assert!(res
            .scrubbed_text
            .contains("WBC: 8,450 /uL (Ref: 4,500 - 11,000)"));

        // Verify Budi Santoso was aggregated with count == 2 (header + clinical note mention).
        let name_item = res
            .items
            .iter()
            .find(|i| i.placeholder == "[PATIENT_NAME]" && i.original == "Budi Santoso")
            .expect("aggregated Budi Santoso item");
        assert_eq!(name_item.count, 2);
    }

    #[test]
    fn scrubs_us_ssn_salutations_and_multicolumn_headers() {
        let sample = "\
Patient Name: Jane Marie Doe   DOB: August 14, 1982   Patient ID: PT-44819
SSN: 123-45-6789
Address: 742 Evergreen Terrace, Apt 4B, Springfield
Contact: (415) 555-0192 or jane.doe@healthmail.org
Notes: Follow up scheduled for Mrs. Sarah Connor and Tn. Ahmad Wijaya (MRN-77310).";

        let res = scrub_pii(sample);
        assert!(res.has_pii);

        for secret in [
            "Jane Marie Doe",
            "August 14, 1982",
            "PT-44819",
            "123-45-6789",
            "742 Evergreen Terrace",
            "(415) 555-0192",
            "jane.doe@healthmail.org",
            "Mrs. Sarah Connor",
            "Tn. Ahmad Wijaya",
            "MRN-77310",
        ] {
            assert!(
                !res.scrubbed_text.contains(secret),
                "Leaked '{secret}' in:\n{}",
                res.scrubbed_text
            );
        }

        // Verify idempotency: scrubbing already-scrubbed text produces zero new redactions.
        let second_pass = scrub_pii(&res.scrubbed_text);
        assert!(
            !second_pass.has_pii,
            "Second pass should be idempotent, found items: {:?}",
            second_pass.items
        );
        assert_eq!(second_pass.scrubbed_text, res.scrubbed_text);
    }

    #[test]
    fn clean_clinical_question_reports_no_pii() {
        let clean = "My fasting glucose is 112 mg/dL, HbA1c is 6.1%, and TSH is 2.4 mIU/L (15 ms. reflex normal). What questions should I ask my doctor?";
        let res = scrub_pii(clean);
        assert!(!res.has_pii);
        assert!(res.items.is_empty());
        assert_eq!(res.scrubbed_text, clean);
    }
}
