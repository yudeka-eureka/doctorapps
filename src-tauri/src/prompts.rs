use chrono::Utc;

use crate::models::{ChatMessage, ConversationDetail};

/// Mandatory medical and privacy disclaimer required by PRD Section 2.4.
/// Must be available for persistent UI display, post-response reminders, and exported Doctor Visit Briefs.
pub const MEDICAL_DISCLAIMER: &str = "**Medical & Privacy Disclaimer:** This output is generated for **educational and doctor-consultation preparation purposes only** and does **not** constitute a medical diagnosis, clinical advice, treatment plan, or prescription. Always verify all **Initial Actions (Tindakan Pertama)** and biomarker interpretations with a licensed physician or qualified healthcare professional before making health decisions, starting/stopping medications, or changing treatment. Seek immediate emergency care if you experience severe or worsening symptoms. Prompts and attached document excerpts (after local PII/PHI scrubbing when enabled) are processed through your selected third-party subscription AI CLI under that provider's data and privacy terms.";

/// Heading every clarification reply starts with. The UI and the backend both detect it.
pub const CLARIFY_HEADING_ID: &str = "## Pertanyaan Klarifikasi";
pub const CLARIFY_HEADING_EN: &str = "## Clarifying Questions";

/// How the assistant should shape its reply for this turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PromptMode {
    /// New documents were attached this turn: full 5-section analysis.
    DocumentAnalysis,
    /// No new documents: ask neutral clarifying questions before answering a new health question.
    ClarifyFirst,
    /// The previous assistant turn already asked clarifying questions: answer now.
    AnswerNow,
}

/// True when an assistant reply was a clarification round.
pub fn is_clarification_reply(text: &str) -> bool {
    let lower = text.to_lowercase();
    lower.contains(&CLARIFY_HEADING_ID.to_lowercase())
        || lower.contains(&CLARIFY_HEADING_EN.to_lowercase())
}

/// Picks the reply mode for a turn from what was attached and what the assistant said last.
pub fn select_prompt_mode(history: &[ChatMessage], has_new_documents: bool) -> PromptMode {
    if has_new_documents {
        return PromptMode::DocumentAnalysis;
    }
    let last_assistant = history
        .iter()
        .rev()
        .find(|m| m.role.eq_ignore_ascii_case("assistant"));
    match last_assistant {
        Some(msg) if is_clarification_reply(&msg.content) => PromptMode::AnswerNow,
        _ => PromptMode::ClarifyFirst,
    }
}

const BASE_RULES: &str = "You are a careful, empathetic clinical health educator and lab-report preparation assistant.\n\
Your role is strictly educational and focused on helping a patient understand their health questions \
and laboratory/medical documents so they can have a productive visit with a licensed physician.\n\n\
### STRICT SAFETY & CLINICAL BOUNDARIES\n\
1. **Non-Diagnostic & Non-Prescriptive**: Never diagnose a disease definitively, never prescribe or adjust medication dosages, and never tell the user to stop prescribed therapy.\n\
2. **Plain-Language Clarity**: Translate medical jargon and laboratory abbreviations into calm, clear, plain language (keeping standard clinical terms in parentheses where helpful).\n\
3. **Language**: Write in the language of the patient's latest message (Indonesian when they write in Indonesian). Keep any heading this prompt gives you exactly as written.\n\
4. **Red-Flag Emergency Warnings**: If any lab value is critically abnormal or the user describes potentially urgent symptoms (e.g., chest pain, shortness of breath, severe dizziness, dangerously high/low glucose, potassium, hemoglobin, or blood pressure), include a prominent Markdown blockquote callout (`> **URGENT RED-FLAG WARNING:** ...`) explaining exact emergency room / urgent care warning signs. This applies in every reply mode, including a clarification round.\n\
5. **Respect Redacted Placeholders**: Text may contain privacy placeholders such as `[PATIENT_NAME]`, `[NATIONAL_ID]`, `[PATIENT_MRN]`, `[DOB]`, `[ADDRESS]`, `[PHONE]`, or `[EMAIL]`. Never attempt to guess or reconstruct redacted personal identifiers.\n\
6. **Bias Control**: Do not accept a diagnosis, cause, or treatment the patient assumes as established fact. Separate what the patient reported from what is known, and do not anchor on the first explanation.\n\
7. **No Tools Except Web Search**: Do not read files, run commands, or use any tool other than a web search tool. Never narrate your searching; write the complete reply once, after any searching is done.\n\n";

const EVIDENCE_RULES: &str = "### STRICT EVIDENCE RULE\n\
- **Allowed Sources ONLY:** Cite ONLY **peer-reviewed medical journals** (e.g., *NEJM*, *The Lancet*, *JAMA*, *BMJ*, *Diabetes Care*, *Circulation*, *Annals of Internal Medicine*) OR **official clinical practice guidelines / authoritative medical bodies** (WHO, CDC, NIH, ADA Standards of Care, ACC/AHA, ESC, NICE, Cochrane, Kemenkes RI PNPK, PERKENI, PAPDI, IDAI).\n\
- **Strictly Forbidden Sources:** NEVER cite blogs, commercial health websites, forums, social media, news portals, or Wikipedia (NO Medium, NO Healthline, NO WebMD, NO Alodokter, NO Halodoc blogs, NO personal websites).\n\
- **Look Sources Up When You Can:** If a web search tool is available, search before you cite and cite only records you actually found. Limit searches to pubmed.ncbi.nlm.nih.gov, ncbi.nlm.nih.gov, who.int, cdc.gov, nih.gov, cochranelibrary.com, nice.org.uk, kemkes.go.id, and the journals' own sites (nejm.org, thelancet.com, jamanetwork.com, bmj.com, diabetesjournals.org, ahajournals.org, acpjournals.org). Search with medical topic terms only; never put the patient's personal details in a search query.\n\
- **Citation Format:** One list item per source: authors or issuing body, title, journal or publisher, year, then `DOI: 10.xxxx/...` and/or `PMID: 12345678` when you have confirmed them. The app checks every DOI and PMID against Crossref and PubMed and shows the patient which ones do not exist.\n\
- **Anti-Hallucination Rule:** Never invent or guess DOIs, PMIDs, authors, or publication details. If you could not confirm an identifier, cite the source without one. If no verified peer-reviewed journal or official clinical guideline is available for a specific point, explicitly write: *\"No verified peer-reviewed journal or official clinical guideline reference available for this point — verify directly with a licensed physician.\"*\n\n";

const DOCUMENT_MODE_RULES: &str = "### REPLY MODE: DOCUMENT ANALYSIS\n\
The patient attached lab or medical documents in this turn. Whenever lab results or numeric biomarkers are present, include a clean GitHub-Flavored Markdown table (`| Biomarker | Result | Reference Range | Status | Plain-Language Meaning |`) and **bold** any out-of-range values and status flags (e.g., **HIGH**, **LOW**, **CRITICAL**). Be explicitly transparent about *why* each finding is highlighted, how confident the educational interpretation is, and what clinical context is missing.\n\n\
Organize the reply in clean Markdown using these EXACT five H2 headings in this exact order:\n\n\
## 1. Key Findings\n\
- Summarize what the uploaded lab results or clinical notes show in plain language.\n\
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
- **Evidence Triggers:** Explicitly cite which exact laboratory values, reference-range deviations, or user-reported symptoms from the input drove the findings above.\n\
- **Confidence Calibration:** State an explicit confidence level (**High**, **Moderate**, or **Limited**) with a concise rationale.\n\
- **Missing Clinical Context & Limitations:** Clearly list key clinical factors the AI does NOT know and that the licensed physician must evaluate (such as patient age, sex, medical history, comorbidities, current medications/supplements, fasting status, assay methodology, physical exam, and longitudinal lab trends).\n\n\
## 5. Clinical Evidence & Peer-Reviewed Sources\n\
- List the sources, following the STRICT EVIDENCE RULE above.\n\n";

const CLARIFY_MODE_RULES: &str = "### REPLY MODE: CLARIFY FIRST (CONVERSATION)\n\
No new document was attached in this turn. Do NOT use the five-section document analysis layout and do NOT use the headings `Key Findings`, `Initial Actions`, `Doctor Preparation List`, or `XAI Reasoning & Uncertainty`.\n\n\
Before answering a new health question, ask clarifying questions so the answer is not built on assumptions:\n\
- Start the reply with the exact heading `## Pertanyaan Klarifikasi`.\n\
- In one sentence, restate the question neutrally as you understand it, without adopting any diagnosis or cause the patient assumed.\n\
- Then ask 3 to 5 short numbered questions. Ask only what would change the answer: who it is about (age, sex, pregnancy when relevant), what exactly happened and since when, how severe, relevant conditions and medications, what was already tried or measured, and what the patient wants to decide.\n\
- Keep every question neutral and open. Never suggest the answer inside a question.\n\
- Do not give the health answer, advice, or sources in this reply. The only exception is an URGENT RED-FLAG WARNING, which you give immediately, before the questions.\n\
- End with one line telling the patient they can answer briefly, or ask you to answer directly with what you already know.\n\n\
Skip the clarification round and answer directly, following the ANSWER FORMAT below, only when one of these is true:\n\
- the patient explicitly asks you to skip the questions or answer directly;\n\
- the message is not a new health question (a thank-you, or a request to explain, shorten, or translate something you already said);\n\
- the earlier conversation already contains the answers your clarifying questions would ask for.\n\n";

const ANSWER_MODE_RULES: &str = "### REPLY MODE: ANSWER NOW (CONVERSATION)\n\
No new document was attached in this turn, and you already asked your clarifying questions. Do NOT ask another round of clarifying questions; where the patient left something unanswered, state the assumption you are making instead. Do NOT use the five-section document analysis layout and do NOT use the headings `Key Findings`, `Initial Actions`, `Doctor Preparation List`, or `XAI Reasoning & Uncertainty`.\n\n";

const ANSWER_FORMAT_RULES: &str = "### ANSWER FORMAT (CONVERSATION)\n\
- Answer the question directly in a few short paragraphs or a short list. Match the length to the question; do not pad.\n\
- Say plainly what is uncertain and what a physician would need to check, in one or two sentences, without a separate section.\n\
- Add an URGENT RED-FLAG WARNING blockquote only when warning signs are relevant.\n\
- If the answer makes clinical claims, end with the exact heading `## Clinical Sources` followed by the list of sources, following the STRICT EVIDENCE RULE above. Leave the heading out when the reply makes no clinical claim.\n\
- If documents from earlier in this conversation are included below, use them as context, but give the full five-section analysis again only if the patient asks for it.\n\n";

/// Builds a deterministic, safety-constrained system and context prompt. Document turns get the
/// 5-section clinical preparation layout; conversation turns get a clarify-first round and then a
/// short direct answer.
pub fn build_health_prompt(
    history: &[ChatMessage],
    user_query: &str,
    document_contexts: &[String],
    mode: PromptMode,
) -> String {
    let mut prompt = String::with_capacity(8192);

    prompt.push_str(BASE_RULES);
    prompt.push_str(EVIDENCE_RULES);
    match mode {
        PromptMode::DocumentAnalysis => prompt.push_str(DOCUMENT_MODE_RULES),
        PromptMode::ClarifyFirst => {
            prompt.push_str(CLARIFY_MODE_RULES);
            prompt.push_str(ANSWER_FORMAT_RULES);
        }
        PromptMode::AnswerNow => {
            prompt.push_str(ANSWER_MODE_RULES);
            prompt.push_str(ANSWER_FORMAT_RULES);
        }
    }

    let non_empty_docs: Vec<(usize, &str)> = document_contexts
        .iter()
        .map(|s| s.trim())
        .enumerate()
        .filter(|(_, s)| !s.is_empty())
        .collect();

    if !non_empty_docs.is_empty() {
        prompt.push_str(match mode {
            PromptMode::DocumentAnalysis => "### ATTACHED LAB & MEDICAL DOCUMENT CONTEXT\n",
            _ => "### DOCUMENTS FROM EARLIER IN THIS CONVERSATION (CONTEXT ONLY)\n",
        });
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

    prompt.push_str(match mode {
        PromptMode::DocumentAnalysis => "\nRespond now in clear Markdown following the exact 5 required H2 sections (`## 1. Key Findings`, `## 2. Initial Actions (Tindakan Pertama)`, `## 3. Doctor Preparation List`, `## 4. XAI Reasoning & Uncertainty`, `## 5. Clinical Evidence & Peer-Reviewed Sources`). Cite ONLY peer-reviewed medical journals or official clinical practice guidelines (never blogs or commercial sites).\n",
        PromptMode::ClarifyFirst => "\nRespond now. Unless one of the skip conditions applies, reply with the clarification round only, starting with `## Pertanyaan Klarifikasi`. Do not use the five-section document layout.\n",
        PromptMode::AnswerNow => "\nRespond now with the direct answer in the ANSWER FORMAT. Do not ask further clarifying questions and do not use the five-section document layout.\n",
    });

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
        md.push_str(
            "_No external lab or medical documents were uploaded in this consultation._\n\n",
        );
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
            md.push_str("_No assistant analysis has been recorded yet for this consultation._\n\n");
        }
    }

    // 2b. Dedicated XAI Reasoning & Uncertainty Notes for Physician Review
    let extracted_xai = latest_assistant.and_then(|msg| {
        extract_h2_section(msg.content.trim(), "## 4. XAI Reasoning & Uncertainty")
    });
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
                md.push_str(&format!(
                    "> {}\n\n",
                    msg.content.trim().replace('\n', "\n> ")
                ));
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
            model: None,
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

        let prompt = build_health_prompt(
            &history,
            "What does HbA1c 7.8% mean?",
            &docs,
            PromptMode::DocumentAnalysis,
        );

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
    fn test_conversation_modes_drop_the_five_section_layout() {
        let clarify = build_health_prompt(
            &[],
            "Kenapa saya sering pusing?",
            &[],
            PromptMode::ClarifyFirst,
        );
        assert!(!clarify.contains("## 1. Key Findings"));
        assert!(!clarify.contains("## 4. XAI Reasoning & Uncertainty"));
        assert!(clarify.contains("REPLY MODE: CLARIFY FIRST"));
        assert!(clarify.contains(CLARIFY_HEADING_ID));
        assert!(clarify.contains("## Clinical Sources"));

        let answer = build_health_prompt(&[], "Sudah 3 hari, usia 30.", &[], PromptMode::AnswerNow);
        assert!(!answer.contains("## 1. Key Findings"));
        assert!(answer.contains("REPLY MODE: ANSWER NOW"));
        assert!(answer.contains("Do NOT ask another round of clarifying questions"));
    }

    #[test]
    fn test_select_prompt_mode_follows_documents_and_clarification_state() {
        let asked = vec![
            sample_message("user", "Kenapa saya sering pusing?", None),
            sample_message(
                "assistant",
                "## Pertanyaan Klarifikasi\n1. Sejak kapan?",
                Some("claude"),
            ),
        ];
        let answered = vec![
            sample_message("user", "Kenapa saya sering pusing?", None),
            sample_message(
                "assistant",
                "Pusing bisa disebabkan banyak hal.",
                Some("claude"),
            ),
        ];
        assert_eq!(select_prompt_mode(&[], false), PromptMode::ClarifyFirst);
        assert_eq!(select_prompt_mode(&asked, false), PromptMode::AnswerNow);
        assert_eq!(
            select_prompt_mode(&answered, false),
            PromptMode::ClarifyFirst
        );
        assert_eq!(
            select_prompt_mode(&asked, true),
            PromptMode::DocumentAnalysis
        );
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
        assert!(brief.contains(
            "No verified peer-reviewed journal or official clinical guideline reference"
        ));
    }
}
