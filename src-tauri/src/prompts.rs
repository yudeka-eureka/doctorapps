use chrono::Utc;

use crate::models::{ChatMessage, ConversationDetail};

/// Mandatory medical and privacy disclaimer required by PRD Section 2.4.
/// Must be available for persistent UI display, post-response reminders, and exported Doctor Visit Briefs.
pub const MEDICAL_DISCLAIMER: &str = "**Medical & Privacy Disclaimer:** This output is generated for **educational and doctor-consultation preparation purposes only** and does **not** constitute a medical diagnosis, clinical advice, treatment plan, or prescription. Always verify all **Initial Actions (Tindakan Pertama)** and biomarker interpretations with a licensed physician or qualified healthcare professional before making health decisions, starting/stopping medications, or changing treatment. Seek immediate emergency care if you experience severe or worsening symptoms. Prompts and attached document excerpts (after local PII/PHI scrubbing when enabled) are processed through your selected third-party subscription AI CLI under that provider's data and privacy terms.";

/// Builds a deterministic, safety-constrained system and context prompt that enforces
/// the 5-section clinical preparation, XAI/HCAI transparency, and peer-reviewed evidence structure.
pub fn build_health_prompt(
    history: &[ChatMessage],
    user_query: &str,
    document_contexts: &[String],
) -> String {
    let mut prompt = String::with_capacity(6144);

    prompt.push_str(
        "You are a careful, empathetic clinical health educator and lab-report preparation assistant.\n\
Your role is strictly educational and focused on helping a patient understand their health questions \
and laboratory/medical documents so they can have a productive visit with a licensed physician.\n\n\
### STRICT SAFETY & CLINICAL BOUNDARIES\n\
1. **Non-Diagnostic & Non-Prescriptive**: Never diagnose a disease definitively, never prescribe or adjust medication dosages, and never tell the user to stop prescribed therapy.\n\
2. **Plain-Language Clarity**: Translate medical jargon and laboratory abbreviations into calm, clear, plain English (keeping standard clinical terms in parentheses where helpful).\n\
3. **Biomarker Table Formatting**: Whenever lab results or numeric biomarkers are present, include a clean GitHub-Flavored Markdown table (`| Biomarker | Result | Reference Range | Status | Plain-Language Meaning |`) and **bold** any out-of-range values and status flags (e.g., **HIGH**, **LOW**, **CRITICAL**).\n\
4. **Red-Flag Emergency Warnings**: If any lab value is critically abnormal or the user describes potentially urgent symptoms (e.g., chest pain, shortness of breath, severe dizziness, dangerously high/low glucose, potassium, hemoglobin, or blood pressure), include a prominent Markdown blockquote callout (`> **URGENT RED-FLAG WARNING:** ...`) explaining exact emergency room / urgent care warning signs.\n\
5. **Respect Redacted Placeholders**: Attached documents may contain privacy placeholders such as `[PATIENT_NAME]`, `[NATIONAL_ID]`, `[PATIENT_MRN]`, `[DOB]`, `[ADDRESS]`, `[PHONE]`, or `[EMAIL]`. Never attempt to guess or reconstruct redacted personal identifiers.\n\
6. **XAI & HCAI Transparency**: Be explicitly transparent about *why* each finding is highlighted (tracing directly to the user's exact numbers/symptoms), how confident the educational interpretation is, and what clinical context is missing that only a licensed physician can assess.\n\
7. **Strict Peer-Reviewed Evidence & Anti-Hallucination Policy**: Ground every clinical reference ONLY in peer-reviewed medical journals or official clinical practice guidelines from authoritative medical bodies. NEVER cite blogs, commercial health sites, forums, social media, news portals, or Wikipedia, and NEVER fabricate DOIs, PMIDs, or citations.\n\n\
### REQUIRED RESPONSE STRUCTURE (MANDATORY)\n\
You MUST organize EVERY response in clean Markdown using these EXACT five H2 headings in this exact order:\n\n\
## 1. Key Findings\n\
- Summarize what the uploaded lab results, clinical notes, or symptoms show in plain language.\n\
- Present extracted biomarkers in a Markdown table comparing the patient's value against reference ranges, bolding abnormal markers (**HIGH**, **LOW**, **CRITICAL**).\n\
- Highlight reassuring normal findings alongside items needing medical review.\n\n\
## 2. Initial Actions (Tindakan Pertama)\n\
- Provide practical, safe, evidence-informed immediate wellness, monitoring, hydration, nutrition, rest, or pre-appointment preparation steps (*Tindakan Pertama*) appropriate while awaiting physician review.\n\
- Explicitly state red-flag warning signs (`> **URGENT RED-FLAG WARNING:** ...` when applicable) that require prompt urgent care or emergency department evaluation.\n\
- Remind the patient not to start or stop prescription medications without consulting their doctor.\n\n\
## 3. Doctor Preparation List\n\
- Provide 3 to 5 targeted, specific questions the patient should ask their physician at their upcoming appointment.\n\
- Suggest useful context to bring to the visit (e.g., symptom timeline, current medications/supplements, fasting status, or prior lab baselines).\n\n\
## 4. XAI Reasoning & Uncertainty\n\
Provide clear Explainable AI (XAI) and Human-Centered AI (HCAI) transparency with these three explicit subsections or bullet points:\n\
- **Evidence Triggers:** Explicitly cite which exact laboratory values, reference-range deviations, or user-reported symptoms from the input drove the findings above.\n\
- **Confidence Calibration:** State an explicit confidence level (**High**, **Moderate**, or **Limited**) with a concise rationale explaining why (e.g., clear numerical thresholds vs. single time-point measurement or unverified fasting status).\n\
- **Missing Clinical Context & Limitations:** Clearly list key clinical factors the AI does NOT know and that the licensed physician must evaluate (such as patient age, sex, medical history, comorbidities, current medications/supplements, fasting status, assay methodology, physical exam, and longitudinal lab trends).\n\n\
## 5. Clinical Evidence & Peer-Reviewed Sources\n\
Follow this **STRICT EVIDENCE RULE** without exception:\n\
- **Allowed Sources ONLY:** Cite ONLY **peer-reviewed medical journals** (e.g., *NEJM*, *The Lancet*, *JAMA*, *BMJ*, *Diabetes Care*, *Circulation*, *Annals of Internal Medicine*, formatted with Journal Name, Year, Article/Guideline Title, and DOI/PMID if known) OR **official clinical practice guidelines / authoritative medical bodies** (WHO, CDC, ADA Standards of Care, ACC/AHA, ESC, NICE, Kemenkes RI PNPK, PERKENI, PAPDI, IDAI).\n\
- **Strictly Forbidden Sources:** NEVER cite blogs, commercial health websites, forums, social media, news portals, or Wikipedia (NO Medium, NO Healthline, NO WebMD, NO Alodokter, NO Halodoc blogs, NO personal websites).\n\
- **Anti-Hallucination Rule:** If no verified peer-reviewed journal or official clinical guideline is available for a specific point, explicitly write: *\"No verified peer-reviewed journal or official clinical guideline reference available for this point — verify directly with a licensed physician.\"* Never invent or guess DOIs, PMIDs, authors, or publication details.\n\n",
    );

    let non_empty_docs: Vec<(usize, &str)> = document_contexts
        .iter()
        .map(|s| s.trim())
        .enumerate()
        .filter(|(_, s)| !s.is_empty())
        .collect();

    if !non_empty_docs.is_empty() {
        prompt.push_str("### ATTACHED LAB & MEDICAL DOCUMENT CONTEXT\n");
        for (idx, doc_text) in non_empty_docs {
            prompt.push_str(&format!(
                "<document index=\"{}\">\n{}\n</document>\n\n",
                idx + 1,
                doc_text
            ));
        }
    }

    // Include prior turns without duplicating the current user query if it was already appended to history.
    let trimmed_query = user_query.trim();
    let effective_history = match history.last() {
        Some(last)
            if last.role.eq_ignore_ascii_case("user") && last.content.trim() == trimmed_query =>
        {
            &history[..history.len() - 1]
        }
        _ => history,
    };

    if !effective_history.is_empty() {
        prompt.push_str("### PRIOR CONVERSATION HISTORY\n");
        let start_idx = effective_history.len().saturating_sub(10);
        for msg in &effective_history[start_idx..] {
            let speaker = if msg.role.eq_ignore_ascii_case("assistant") {
                "Assistant"
            } else {
                "Patient"
            };
            prompt.push_str(&format!("[{}]:\n{}\n\n", speaker, msg.content.trim()));
        }
    }

    prompt.push_str("### CURRENT PATIENT QUESTION\n");
    if trimmed_query.is_empty() {
        prompt.push_str(
            "Please review my attached lab/medical documents and explain the key findings, safe initial actions (Tindakan Pertama), and questions for my doctor.\n",
        );
    } else {
        prompt.push_str(trimmed_query);
        prompt.push('\n');
    }

    prompt.push_str(
        "\nRespond now in clear Markdown following the exact 5 required H2 sections (`## 1. Key Findings`, `## 2. Initial Actions (Tindakan Pertama)`, `## 3. Doctor Preparation List`, `## 4. XAI Reasoning & Uncertainty`, `## 5. Clinical Evidence & Peer-Reviewed Sources`). Cite ONLY peer-reviewed medical journals or official clinical practice guidelines (never blogs or commercial sites).\n",
    );

    prompt
}

/// Generates a clean, printable Markdown **Doctor Visit Brief** summarizing a health consultation,
/// attached lab documents, latest structured findings/actions/questions, XAI reasoning & uncertainty
/// transparency notes, peer-reviewed journal & clinical guideline references, Q&A transcript highlights,
/// and the mandatory medical disclaimer.
pub fn generate_doctor_brief_markdown(conversation: &ConversationDetail) -> String {
    let generated_at = Utc::now().format("%Y-%m-%d %H:%M UTC").to_string();
    let title = if conversation.title.trim().is_empty() {
        "Health Consultation"
    } else {
        conversation.title.trim()
    };

    let mut md = String::with_capacity(4096);

    md.push_str("# Doctor Visit Brief\n\n");
    md.push_str(&format!("- **Consultation Topic:** {}\n", title));
    md.push_str(&format!("- **Generated On:** {}\n", generated_at));
    if !conversation.created_at.trim().is_empty() {
        md.push_str(&format!(
            "- **Consultation Started:** {}\n",
            conversation.created_at.trim()
        ));
    }
    md.push_str(&format!(
        "- **Documents Reviewed:** {}\n\n",
        conversation.documents.len()
    ));

    md.push_str("---\n\n");

    // 1. Uploaded Lab & Medical Documents
    md.push_str("## Uploaded Lab & Medical Documents\n\n");
    if conversation.documents.is_empty() {
        md.push_str("_No external lab or medical documents were uploaded in this consultation._\n\n");
    } else {
        md.push_str("| # | Document Name | Format | Extracted Size | Privacy Redactions |\n");
        md.push_str("|---|---|---|---|---|\n");
        for (idx, doc) in conversation.documents.iter().enumerate() {
            let redaction_total: usize = doc.redactions.iter().map(|r| r.count).sum();
            let redaction_label = if redaction_total > 0 {
                format!("{} PII item(s) masked", redaction_total)
            } else {
                "None detected".to_string()
            };
            let safe_name = doc.filename.replace('|', "\\|");
            md.push_str(&format!(
                "| {} | {} | {} | {} chars | {} |\n",
                idx + 1,
                safe_name,
                doc.file_type.to_uppercase(),
                doc.char_count,
                redaction_label
            ));
        }
        md.push('\n');
    }

    // 2. Latest Structured Summary (Key Findings, Initial Actions, Doctor Prep, XAI, Clinical Evidence)
    md.push_str("## Latest Clinical Preparation Summary\n\n");
    let latest_assistant = conversation
        .messages
        .iter()
        .rev()
        .find(|m| m.role.eq_ignore_ascii_case("assistant") && !m.content.trim().is_empty());

    match latest_assistant {
        Some(assistant_msg) => {
            md.push_str(assistant_msg.content.trim());
            md.push_str("\n\n");
        }
        None => {
            md.push_str(
                "_No assistant analysis has been recorded yet for this consultation._\n\n",
            );
        }
    }

    // 2b. Dedicated XAI Reasoning & Uncertainty Notes for Physician Review
    let extracted_xai = latest_assistant
        .and_then(|msg| extract_h2_section(msg.content.trim(), "## 4. XAI Reasoning & Uncertainty"));
    let extracted_sources = latest_assistant.and_then(|msg| {
        extract_h2_section(
            msg.content.trim(),
            "## 5. Clinical Evidence & Peer-Reviewed Sources",
        )
    });

    md.push_str("---\n\n");
    md.push_str("## XAI Reasoning & Uncertainty Notes\n\n");
    match extracted_xai {
        Some(xai_body) => {
            md.push_str(&xai_body);
            md.push_str("\n\n");
        }
        None => {
            md.push_str(
                "- **Evidence Triggers:** Derived from the patient's uploaded laboratory excerpts and consultation questions above.\n\
- **Confidence Calibration:** **Limited / Uncalibrated** — No dedicated XAI reasoning section was recorded in the latest assistant message.\n\
- **Missing Clinical Context & Limitations:** Patient age, medical history, comorbidities, current medications/supplements, fasting status, and physical examination findings were not available to the AI and must be evaluated directly by a licensed physician.\n\n",
            );
        }
    }

    // 2c. Dedicated Peer-Reviewed Journal & Clinical Guideline References
    md.push_str("## Peer-Reviewed Journal & Clinical Guideline References\n\n");
    match extracted_sources {
        Some(sources_body) => {
            md.push_str(&sources_body);
            md.push_str("\n\n");
        }
        None => {
            md.push_str(
                "_No verified peer-reviewed journal or official clinical guideline reference was recorded in the latest assistant message — verify all clinical points directly with a licensed physician (no blogs or unverified web sources permitted)._\n\n",
            );
        }
    }

    // 3. Full Q&A Consultation Highlights
    md.push_str("---\n\n");
    md.push_str("## Consultation Q&A Highlights\n\n");
    if conversation.messages.is_empty() {
        md.push_str("_No messages recorded in this session._\n\n");
    } else {
        let mut turn_number = 0usize;
        for msg in &conversation.messages {
            let is_user = msg.role.eq_ignore_ascii_case("user");
            if is_user {
                turn_number += 1;
                md.push_str(&format!("### Question {}\n\n", turn_number));
                md.push_str(&format!("> {}\n\n", msg.content.trim().replace('\n', "\n> ")));
            } else if msg.role.eq_ignore_ascii_case("assistant") {
                let provider_badge = msg
                    .provider
                    .as_deref()
                    .filter(|p| !p.trim().is_empty())
                    .map(|p| format!(" _(via {})_", p))
                    .unwrap_or_default();
                md.push_str(&format!("**Prepared Guidance{}:**\n\n", provider_badge));
                let summary_excerpt = summarize_for_highlights(msg.content.trim(), 900);
                md.push_str(&summary_excerpt);
                md.push_str("\n\n");
            }
        }
    }

    // 4. Patient Notes section for the clinic visit
    md.push_str("---\n\n");
    md.push_str("## Physician Notes (During Appointment)\n\n");
    md.push_str("- [ ] Reviewed abnormal lab markers & clinical trends\n");
    md.push_str("- [ ] Verified missing clinical context (age, comorbidities, medications, fasting status) & XAI uncertainty notes\n");
    md.push_str("- [ ] Confirmed safe next steps / follow-up testing schedule against clinical guidelines\n");
    md.push_str("- [ ] Clarified medication, supplement, or lifestyle adjustments\n\n");

    // 5. Mandatory Medical Disclaimer
    md.push_str("---\n\n");
    md.push_str("## Mandatory Medical Disclaimer\n\n");
    md.push_str(MEDICAL_DISCLAIMER);
    md.push('\n');

    md
}

/// Extracts the Markdown body under a specific `## ` heading up to the next `## ` heading (or EOF).
fn extract_h2_section(markdown: &str, heading: &str) -> Option<String> {
    let target = heading.trim().to_ascii_lowercase();
    let mut collecting = false;
    let mut lines: Vec<&str> = Vec::new();

    for line in markdown.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("## ") {
            if collecting {
                break;
            }
            if trimmed.to_ascii_lowercase() == target {
                collecting = true;
                continue;
            }
        } else if collecting {
            lines.push(line);
        }
    }

    if !collecting {
        return None;
    }

    let body = lines.join("\n").trim().to_string();
    if body.is_empty() {
        None
    } else {
        Some(body)
    }
}

fn summarize_for_highlights(text: &str, max_chars: usize) -> String {
    let char_count = text.chars().count();
    if char_count <= max_chars {
        return text.to_string();
    }
    let truncated: String = text.chars().take(max_chars).collect();
    if let Some(last_newline) = truncated.rfind('\n') {
        if last_newline > max_chars / 2 {
            return format!(
                "{}\n\n_(Full response shown in Latest Clinical Preparation Summary above.)_",
                truncated[..last_newline].trim_end()
            );
        }
    }
    format!(
        "{}...\n\n_(Full response shown in Latest Clinical Preparation Summary above.)_",
        truncated.trim_end()
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{ChatMessage, ConversationDetail, DocumentAttachment, RedactionItem};

    fn sample_message(role: &str, content: &str, provider: Option<&str>) -> ChatMessage {
        ChatMessage {
            id: format!("msg-{}", role),
            conversation_id: "conv-1".to_string(),
            role: role.to_string(),
            content: content.to_string(),
            provider: provider.map(|p| p.to_string()),
            attachment_ids: vec![],
            disclaimer_appended: role == "assistant",
            created_at: "2026-05-01T09:00:00Z".to_string(),
        }
    }

    #[test]
    fn test_medical_disclaimer_contains_mandatory_prd_clauses() {
        let lower = MEDICAL_DISCLAIMER.to_lowercase();
        assert!(lower.contains("educational"));
        assert!(lower.contains("not") && lower.contains("diagnosis"));
        assert!(lower.contains("prescription"));
        assert!(lower.contains("initial actions (tindakan pertama)"));
        assert!(lower.contains("licensed"));
        assert!(lower.contains("third-party") && lower.contains("cli"));
    }

    #[test]
    fn test_build_health_prompt_enforces_five_required_xai_and_evidence_sections() {
        let history = vec![
            sample_message("user", "I uploaded my fasting blood work.", None),
            sample_message(
                "assistant",
                "## 1. Key Findings\nInitial summary",
                Some("claude"),
            ),
            // Simulate caller having already saved the current user query into history
            sample_message("user", "What does HbA1c 7.8% mean?", None),
        ];
        let docs = vec![
            "Patient: [PATIENT_NAME]\nHbA1c: 7.8% (Ref: 4.0 - 5.6%)\nLDL: 168 mg/dL".to_string(),
        ];

        let prompt = build_health_prompt(&history, "What does HbA1c 7.8% mean?", &docs);

        // Verify all 5 mandatory H2 headings
        assert!(prompt.contains("## 1. Key Findings"));
        assert!(prompt.contains("## 2. Initial Actions (Tindakan Pertama)"));
        assert!(prompt.contains("## 3. Doctor Preparation List"));
        assert!(prompt.contains("## 4. XAI Reasoning & Uncertainty"));
        assert!(prompt.contains("## 5. Clinical Evidence & Peer-Reviewed Sources"));

        // Verify XAI & HCAI transparency requirements
        assert!(prompt.contains("Evidence Triggers"));
        assert!(prompt.contains("Confidence Calibration"));
        assert!(prompt.contains("Missing Clinical Context & Limitations"));

        // Verify strict peer-reviewed journal / clinical guideline & anti-hallucination rules
        assert!(prompt.contains("NEJM"));
        assert!(prompt.contains("The Lancet"));
        assert!(prompt.contains("Diabetes Care"));
        assert!(prompt.contains("Circulation"));
        assert!(prompt.contains("PERKENI"));
        assert!(prompt.contains("Kemenkes RI PNPK"));
        assert!(prompt.contains("No verified peer-reviewed journal or official clinical guideline reference available for this point — verify directly with a licensed physician."));
        assert!(prompt.contains("NO Healthline"));
        assert!(prompt.contains("NO WebMD"));
        assert!(prompt.contains("NO Alodokter"));

        // Verify context & history wiring
        assert!(prompt.contains("HbA1c: 7.8%"));
        assert!(prompt.contains("[PATIENT_NAME]"));
        assert!(prompt.contains("I uploaded my fasting blood work."));

        // Ensure trailing current query was not duplicated in PRIOR CONVERSATION HISTORY
        let occurrences = prompt.matches("What does HbA1c 7.8% mean?").count();
        assert_eq!(occurrences, 1);
    }

    #[test]
    fn test_generate_doctor_brief_markdown_includes_xai_evidence_docs_qa_and_disclaimer() {
        let assistant_reply = "\
## 1. Key Findings
| Biomarker | Result | Reference Range | Status | Plain-Language Meaning |
|---|---|---|---|---|
| HbA1c | **7.8%** | 4.0 - 5.6% | **HIGH** | Elevated 3-month average blood glucose |

## 2. Initial Actions (Tindakan Pertama)
- Stay well hydrated with water and avoid sugary beverages before your visit.

## 3. Doctor Preparation List
1. Should we repeat a fasting glucose and comprehensive metabolic panel?

## 4. XAI Reasoning & Uncertainty
- **Evidence Triggers:** HbA1c 7.8% vs 4.0 - 5.6% reference range.
- **Confidence Calibration:** **Moderate** — Single lab report without clinical history.
- **Missing Clinical Context & Limitations:** Patient age, current medications, and fasting status are unknown.

## 5. Clinical Evidence & Peer-Reviewed Sources
- **American Diabetes Association.** *Standards of Care in Diabetes—2024.* *Diabetes Care*. 2024;47(Suppl. 1):S1–S321.
- **PERKENI.** *Pedoman Pengelolaan dan Pencegahan Diabetes Melitus Tipe 2 Dewasa di Indonesia.* 2021.";

        let conv = ConversationDetail {
            id: "conv-123".to_string(),
            title: "HbA1c & Lipid Panel Review".to_string(),
            created_at: "2026-05-01T08:30:00Z".to_string(),
            updated_at: "2026-05-01T08:35:00Z".to_string(),
            messages: vec![
                sample_message(
                    "user",
                    "Please explain my HbA1c lab report before my clinic appointment.",
                    None,
                ),
                sample_message("assistant", assistant_reply, Some("antigravity")),
            ],
            documents: vec![DocumentAttachment {
                id: "doc-1".to_string(),
                conversation_id: Some("conv-123".to_string()),
                filename: "sample_lab_report.pdf".to_string(),
                file_type: "pdf".to_string(),
                raw_text: "raw".to_string(),
                scrubbed_text: "scrubbed".to_string(),
                redactions: vec![RedactionItem {
                    category: "Patient Name".to_string(),
                    original: "Budi Santoso".to_string(),
                    placeholder: "[PATIENT_NAME]".to_string(),
                    count: 2,
                }],
                char_count: 245,
                created_at: "2026-05-01T08:30:00Z".to_string(),
            }],
        };

        let brief = generate_doctor_brief_markdown(&conv);
        assert!(brief.contains("# Doctor Visit Brief"));
        assert!(brief.contains("HbA1c & Lipid Panel Review"));
        assert!(brief.contains("Generated On:"));
        assert!(brief.contains("sample_lab_report.pdf"));
        assert!(brief.contains("2 PII item(s) masked"));
        assert!(brief.contains("## 1. Key Findings"));
        assert!(brief.contains("## 2. Initial Actions (Tindakan Pertama)"));
        assert!(brief.contains("## 3. Doctor Preparation List"));
        assert!(brief.contains("## 4. XAI Reasoning & Uncertainty"));
        assert!(brief.contains("## 5. Clinical Evidence & Peer-Reviewed Sources"));
        assert!(brief.contains("## XAI Reasoning & Uncertainty Notes"));
        assert!(brief.contains("## Peer-Reviewed Journal & Clinical Guideline References"));
        assert!(brief.contains("Diabetes Care"));
        assert!(brief.contains("PERKENI"));
        assert!(brief.contains("## Consultation Q&A Highlights"));
        assert!(brief.contains(MEDICAL_DISCLAIMER));
    }

    #[test]
    fn test_generate_doctor_brief_markdown_fallbacks_when_xai_and_sources_missing() {
        let conv = ConversationDetail {
            id: "conv-legacy".to_string(),
            title: "Legacy Check".to_string(),
            created_at: "2026-05-01T08:30:00Z".to_string(),
            updated_at: "2026-05-01T08:35:00Z".to_string(),
            messages: vec![sample_message(
                "assistant",
                "## 1. Key Findings\nNormal labs.",
                Some("claude"),
            )],
            documents: vec![],
        };

        let brief = generate_doctor_brief_markdown(&conv);
        assert!(brief.contains("## XAI Reasoning & Uncertainty Notes"));
        assert!(brief.contains("Missing Clinical Context & Limitations"));
        assert!(brief.contains("## Peer-Reviewed Journal & Clinical Guideline References"));
        assert!(brief.contains("No verified peer-reviewed journal or official clinical guideline reference"));
    }
}
