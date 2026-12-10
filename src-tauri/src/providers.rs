use std::path::{Path, PathBuf};
use std::process::{Command as StdCommand, Stdio};
use std::time::{Duration, Instant};

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::Command as TokioCommand;

use crate::models::{ProviderId, ProviderStatus};

const HEALTH_CHECK_TIMEOUT: Duration = Duration::from_secs(2);

/// Returns static, non-interactive CLI argument arrays for each supported subscription CLI.
/// User prompts and document text are NEVER interpolated into CLI arguments; they are piped strictly via `stdin`.
pub fn cli_args_for_provider(provider: ProviderId) -> &'static [&'static str] {
    match provider {
        ProviderId::Antigravity => &["-p", "--output-format", "text", "--disable-slash-commands"],
        ProviderId::Claude => &["-p", "--output-format", "text"],
        ProviderId::Codex => &["exec", "-"],
        ProviderId::Gemini => &[
            "-p",
            "Analyze the health question and lab context provided on stdin following the required 5-section clinical, XAI, and peer-reviewed evidence structure.",
        ],
    }
}

fn is_mock_ai_enabled() -> bool {
    std::env::var("DOCTORAPPS_MOCK_AI")
        .map(|v| v.trim() == "1" || v.trim().eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

/// Resolves the absolute binary path for a provider CLI by searching `PATH` and standard
/// user/system CLI installation directories without invoking a shell.
pub fn resolve_provider_binary(provider: ProviderId) -> Option<PathBuf> {
    let bin = provider.binary_name();
    let mut search_dirs: Vec<PathBuf> = Vec::new();

    if let Ok(home) = std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE")) {
        let home_path = PathBuf::from(home.trim());
        search_dirs.push(home_path.join(".local").join("bin"));
        search_dirs.push(home_path.join(".cargo").join("bin"));
        search_dirs.push(home_path.join(".npm-global").join("bin"));
        search_dirs.push(home_path.join("bin"));
    }

    #[cfg(not(target_os = "windows"))]
    {
        search_dirs.push(PathBuf::from("/opt/homebrew/bin"));
        search_dirs.push(PathBuf::from("/usr/local/bin"));
        search_dirs.push(PathBuf::from("/usr/bin"));
    }

    #[cfg(target_os = "windows")]
    {
        if let Ok(appdata) = std::env::var("APPDATA") {
            search_dirs.push(PathBuf::from(appdata).join("npm"));
        }
    }

    if let Ok(path_var) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_var) {
            if !search_dirs.contains(&dir) {
                search_dirs.push(dir);
            }
        }
    }

    for dir in search_dirs {
        let candidate = dir.join(bin);
        if is_executable_file(&candidate) {
            return Some(candidate);
        }
        #[cfg(target_os = "windows")]
        {
            for ext in ["exe", "cmd", "bat"] {
                let with_ext = dir.join(format!("{bin}.{ext}"));
                if with_ext.is_file() {
                    return Some(with_ext);
                }
            }
        }
    }

    None
}

fn is_executable_file(path: &Path) -> bool {
    if !path.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(meta) = std::fs::metadata(path) {
            return (meta.permissions().mode() & 0o111) != 0;
        }
        false
    }
    #[cfg(not(unix))]
    {
        true
    }
}

/// Checks local credential/session indicators for the target subscription CLI.
fn detect_auth_indicator(provider: ProviderId) -> bool {
    let home = match std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE")) {
        Ok(val) if !val.trim().is_empty() => PathBuf::from(val.trim()),
        _ => return false,
    };

    match provider {
        ProviderId::Antigravity => {
            has_non_empty_dir_or_file(&home.join(".gemini").join("antigravity"))
                || has_non_empty_dir_or_file(&home.join(".agy"))
                || has_non_empty_dir_or_file(&home.join(".config").join("antigravity"))
                || has_non_empty_dir_or_file(&home.join(".config").join("agy"))
        }
        ProviderId::Claude => {
            std::env::var("ANTHROPIC_API_KEY")
                .map(|k| !k.trim().is_empty())
                .unwrap_or(false)
                || home.join(".claude.json").is_file()
                || has_non_empty_dir_or_file(&home.join(".claude"))
                || has_non_empty_dir_or_file(&home.join(".config").join("claude"))
        }
        ProviderId::Codex => {
            std::env::var("OPENAI_API_KEY")
                .map(|k| !k.trim().is_empty())
                .unwrap_or(false)
                || has_non_empty_dir_or_file(&home.join(".codex"))
                || has_non_empty_dir_or_file(&home.join(".config").join("codex"))
        }
        ProviderId::Gemini => {
            std::env::var("GEMINI_API_KEY")
                .or_else(|_| std::env::var("GOOGLE_API_KEY"))
                .map(|k| !k.trim().is_empty())
                .unwrap_or(false)
                || home.join(".gemini").join("oauth_creds.json").is_file()
                || home.join(".gemini").join("google_accounts.json").is_file()
                || home.join(".gemini").join("settings.json").is_file()
                || has_non_empty_dir_or_file(&home.join(".config").join("gemini"))
        }
    }
}

fn has_non_empty_dir_or_file(path: &Path) -> bool {
    if path.is_file() {
        return true;
    }
    if path.is_dir() {
        if let Ok(mut entries) = std::fs::read_dir(path) {
            return entries.next().is_some();
        }
    }
    false
}

/// Runs `<binary> --version` directly (no shell) with a strict 2-second timeout.
fn probe_binary_version(bin_path: &Path, timeout: Duration) -> Result<String, String> {
    let mut child = StdCommand::new(bin_path)
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Failed to spawn '{}': {e}", bin_path.display()))?;

    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let mut stdout_str = String::new();
                let mut stderr_str = String::new();
                if let Some(mut out) = child.stdout.take() {
                    use std::io::Read;
                    let _ = out.read_to_string(&mut stdout_str);
                }
                if let Some(mut err) = child.stderr.take() {
                    use std::io::Read;
                    let _ = err.read_to_string(&mut stderr_str);
                }

                let combined = if !stdout_str.trim().is_empty() {
                    stdout_str.trim().to_string()
                } else {
                    stderr_str.trim().to_string()
                };

                if status.success() {
                    let first_line = combined
                        .lines()
                        .next()
                        .unwrap_or("installed")
                        .trim()
                        .to_string();
                    return Ok(first_line);
                } else {
                    return Err(if combined.is_empty() {
                        format!("Exited with status {status}")
                    } else {
                        combined.lines().next().unwrap_or("CLI error").to_string()
                    });
                }
            }
            Ok(None) => {
                if start.elapsed() >= timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err("Timed out after 2s checking CLI version".to_string());
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("Error waiting on CLI check: {e}"));
            }
        }
    }
}

/// Performs a fast (< 2s) health check for a single subscription CLI provider.
pub fn check_provider(id: ProviderId) -> ProviderStatus {
    let name = id.display_name().to_string();
    let binary = id.binary_name().to_string();
    let mock_mode = is_mock_ai_enabled();

    let Some(bin_path) = resolve_provider_binary(id) else {
        let status_message = if mock_mode {
            format!("{binary} · Mock AI ready")
        } else {
            format!("{binary} · Not installed")
        };
        return ProviderStatus {
            id,
            name,
            binary,
            installed: mock_mode,
            authenticated: mock_mode,
            reachable: mock_mode,
            version: if mock_mode {
                Some("mock-1.0".to_string())
            } else {
                None
            },
            status_message,
        };
    };

    match probe_binary_version(&bin_path, HEALTH_CHECK_TIMEOUT) {
        Ok(ver) => {
            let auth_detected = detect_auth_indicator(id) || mock_mode;
            let clean_ver = ver.trim_start_matches(&binary).trim().to_string();
            let display_ver = if clean_ver.is_empty() {
                ver.clone()
            } else {
                clean_ver
            };

            let status_message = if auth_detected {
                format!("{binary} {display_ver} · Ready")
            } else {
                format!("{binary} {display_ver} · Check login")
            };

            ProviderStatus {
                id,
                name,
                binary,
                installed: true,
                authenticated: auth_detected,
                reachable: true,
                version: Some(display_ver),
                status_message,
            }
        }
        Err(err) => ProviderStatus {
            id,
            name,
            binary: binary.clone(),
            installed: true,
            authenticated: mock_mode,
            reachable: mock_mode,
            version: None,
            status_message: if mock_mode {
                format!("{binary} · Mock AI ready")
            } else {
                format!("{binary} · Unreachable ({err})")
            },
        },
    }
}

/// Checks all 4 supported subscription CLI providers in parallel OS threads so total latency stays <= 2s.
pub fn check_all_providers() -> Vec<ProviderStatus> {
    let handles: Vec<_> = ProviderId::ALL
        .into_iter()
        .map(|id| std::thread::spawn(move || check_provider(id)))
        .collect();

    handles
        .into_iter()
        .filter_map(|h| h.join().ok())
        .collect()
}

/// Incremental UTF-8 byte-stream decoder ensuring multi-byte characters split across
/// small 64–128 byte subprocess `read()` buffers are emitted without corruption.
struct Utf8ChunkDecoder {
    pending: Vec<u8>,
}

impl Utf8ChunkDecoder {
    fn new() -> Self {
        Self {
            pending: Vec::with_capacity(256),
        }
    }

    fn push_bytes<F>(&mut self, bytes: &[u8], full_output: &mut String, on_chunk: &mut F)
    where
        F: FnMut(&str),
    {
        self.pending.extend_from_slice(bytes);

        loop {
            match std::str::from_utf8(&self.pending) {
                Ok(valid) => {
                    if !valid.is_empty() {
                        on_chunk(valid);
                        full_output.push_str(valid);
                    }
                    self.pending.clear();
                    break;
                }
                Err(err) => {
                    let valid_up_to = err.valid_up_to();
                    if valid_up_to > 0 {
                        if let Ok(valid) = std::str::from_utf8(&self.pending[..valid_up_to]) {
                            if !valid.is_empty() {
                                on_chunk(valid);
                                full_output.push_str(valid);
                            }
                        }
                        self.pending.drain(..valid_up_to);
                    }

                    match err.error_len() {
                        Some(invalid_len) => {
                            on_chunk("\u{FFFD}");
                            full_output.push('\u{FFFD}');
                            self.pending.drain(..invalid_len);
                        }
                        None => {
                            // Incomplete trailing UTF-8 codepoint (1..=3 bytes); wait for next read()
                            break;
                        }
                    }
                }
            }
        }
    }

    fn finish<F>(&mut self, full_output: &mut String, on_chunk: &mut F)
    where
        F: FnMut(&str),
    {
        if !self.pending.is_empty() {
            let lossy = String::from_utf8_lossy(&self.pending);
            on_chunk(&lossy);
            full_output.push_str(&lossy);
            self.pending.clear();
        }
    }
}

/// Streams a structured health analysis response from the selected subscription CLI subprocess.
///
/// Security Guarantee (PRD Section 4.3):
/// - Invokes the resolved binary directly via `tokio::process::Command::new(bin_path)` (NEVER `sh -c` or `cmd /C`).
/// - Uses fixed static CLI flag slices and pipes the prompt exclusively through `stdin`.
pub async fn stream_chat<F>(
    provider: ProviderId,
    prompt: &str,
    mut on_chunk: F,
) -> Result<String, String>
where
    F: FnMut(&str) + Send,
{
    if prompt.trim().is_empty() {
        return Err("Prompt cannot be empty.".to_string());
    }

    if is_mock_ai_enabled() {
        return stream_mock_health_response(provider, prompt, &mut on_chunk).await;
    }

    let bin_path = resolve_provider_binary(provider).ok_or_else(|| {
        format!(
            "{} CLI ('{}') is not installed on this machine. Install '{}' and sign in with your subscription account, or switch to another active provider in the AI CLI bar.",
            provider.display_name(),
            provider.binary_name(),
            provider.binary_name()
        )
    })?;

    let args = cli_args_for_provider(provider);

    let mut child = TokioCommand::new(&bin_path)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| {
            format!(
                "Failed to launch {} CLI ('{}'): {e}",
                provider.display_name(),
                bin_path.display()
            )
        })?;

    let prompt_bytes = prompt.as_bytes().to_vec();
    if let Some(mut stdin) = child.stdin.take() {
        tokio::spawn(async move {
            let _ = stdin.write_all(&prompt_bytes).await;
            let _ = stdin.shutdown().await;
        });
    }

    let mut stdout = child
        .stdout
        .take()
        .ok_or_else(|| "Failed to attach stdout pipe to CLI subprocess.".to_string())?;
    let mut stderr = child
        .stderr
        .take()
        .ok_or_else(|| "Failed to attach stderr pipe to CLI subprocess.".to_string())?;

    let stderr_task = tokio::spawn(async move {
        let mut err_bytes = Vec::new();
        let _ = stderr.read_to_end(&mut err_bytes).await;
        String::from_utf8_lossy(&err_bytes).trim().to_string()
    });

    // Small 96-byte buffer keeps token-by-token UI streaming latency well below 50 ms.
    let mut buf = [0u8; 96];
    let mut decoder = Utf8ChunkDecoder::new();
    let mut full_output = String::new();

    loop {
        let n = stdout
            .read(&mut buf)
            .await
            .map_err(|e| format!("Error reading stream from {}: {e}", provider.display_name()))?;
        if n == 0 {
            break;
        }
        decoder.push_bytes(&buf[..n], &mut full_output, &mut on_chunk);
    }
    decoder.finish(&mut full_output, &mut on_chunk);

    let status = child
        .wait()
        .await
        .map_err(|e| format!("Failed waiting for {} CLI exit: {e}", provider.display_name()))?;
    let stderr_text = stderr_task.await.unwrap_or_default();

    if !status.success() {
        let detail = if !stderr_text.is_empty() {
            stderr_text
        } else if !full_output.trim().is_empty() {
            full_output.trim().to_string()
        } else {
            format!("process exited with status {status}")
        };
        return Err(format!(
            "{} CLI ('{}') returned an error: {}. Please verify you are signed in (`{}` in terminal) or switch to another AI CLI provider.",
            provider.display_name(),
            provider.binary_name(),
            detail,
            provider.binary_name()
        ));
    }

    let trimmed = full_output.trim().to_string();
    if trimmed.is_empty() {
        return Err(format!(
            "{} CLI ('{}') returned an empty response.{}",
            provider.display_name(),
            provider.binary_name(),
            if stderr_text.is_empty() {
                " Verify your CLI subscription session is active.".to_string()
            } else {
                format!(" Details: {stderr_text}")
            }
        ));
    }

    Ok(full_output)
}

/// Deterministic, token-streamed structured 5-section clinical, XAI, and peer-reviewed evidence analysis
/// activated ONLY when `DOCTORAPPS_MOCK_AI=1` is explicitly set for automated unit and offline UI verification.
async fn stream_mock_health_response<F>(
    provider: ProviderId,
    prompt: &str,
    on_chunk: &mut F,
) -> Result<String, String>
where
    F: FnMut(&str) + Send,
{
    let has_hba1c = prompt.to_ascii_lowercase().contains("hba1c");
    let has_ldl = prompt.to_ascii_lowercase().contains("ldl");

    let (biomarker_rows, evidence_triggers, evidence_sources) = if has_hba1c || has_ldl {
        (
            "| HbA1c (Glycated Hemoglobin) | **7.8%** | 4.0 – 5.6% | **HIGH** | Reflects elevated average blood glucose over the past 8–12 weeks |\n\
| LDL Cholesterol | **168 mg/dL** | < 100 mg/dL | **HIGH** | Elevated low-density lipoprotein cholesterol associated with cardiovascular risk |",
            "Extracted laboratory inputs **HbA1c = 7.8%** (above the 4.0–5.6% reference range and above the 6.5% glycemic threshold) and **LDL Cholesterol = 168 mg/dL** (above the < 100 mg/dL optimal threshold) directly triggered the glycemic and lipid findings above.",
            "- **American Diabetes Association (ADA).** *Standards of Care in Diabetes—2024.* *Diabetes Care*. 2024;47(Suppl. 1):S1–S321. DOI: `10.2337/dc24-SINT` (Glycemic diagnosis/monitoring thresholds for HbA1c and comprehensive diabetes care).\n\
- **Grundy SM, Stone NJ, Bailey AL, et al.** *2018 AHA/ACC/AACVPR/AAPA/ABC/ACPM/ADA/AGS/APhA/ASPC/NLA/PCNA Guideline on the Management of Blood Cholesterol.* *Circulation*. 2019;139(25):e1082–e1143. DOI: `10.1161/CIR.0000000000000625` (LDL-C cardiovascular risk stratification and lifestyle/pharmacologic management principles).\n\
- **PERKENI (Perkumpulan Endokrinologi Indonesia).** *Pedoman Pengelolaan dan Pencegahan Diabetes Melitus Tipe 2 Dewasa di Indonesia.* Jakarta: PB PERKENI; 2021. (National Indonesian clinical practice guideline for adult Type 2 diabetes screening, HbA1c interpretation, and initial lifestyle counseling).\n\
- **World Health Organization (WHO).** *Use of Glycated Haemoglobin (HbA1c) in the Diagnosis of Diabetes Mellitus: Abbreviated Report of a WHO Consultation.* Geneva: World Health Organization; 2011. (International reference standards and limitations of HbA1c testing).",
        )
    } else {
        (
            "| Fasting Glucose | **114 mg/dL** | 70 – 99 mg/dL | **HIGH** | Mildly above standard fasting reference range |\n\
| Hemoglobin (Hb) | 14.2 g/dL | 13.0 – 17.0 g/dL | Normal | Within expected adult oxygen-carrying reference range |",
            "Extracted laboratory inputs **Fasting Glucose = 114 mg/dL** (above the 70–99 mg/dL normoglycemic range, within the 100–125 mg/dL impaired fasting glucose band) and **Hemoglobin = 14.2 g/dL** (within the 13.0–17.0 g/dL reference range) directly drove the findings above.",
            "- **American Diabetes Association (ADA).** *Standards of Care in Diabetes—2024.* *Diabetes Care*. 2024;47(Suppl. 1):S1–S321. DOI: `10.2337/dc24-SINT` (Fasting plasma glucose diagnostic categories and impaired fasting glucose follow-up).\n\
- **PERKENI (Perkumpulan Endokrinologi Indonesia).** *Pedoman Pengelolaan dan Pencegahan Diabetes Melitus Tipe 2 Dewasa di Indonesia.* Jakarta: PB PERKENI; 2021. (Indonesian clinical practice guideline for fasting glucose screening and lifestyle intervention).\n\
- **World Health Organization (WHO).** *Haemoglobin Concentrations for the Diagnosis of Anaemia and Assessment of Severity.* Geneva: World Health Organization; 2011. (Authoritative reference thresholds for adult hemoglobin interpretation).",
        )
    };

    let mock_markdown = format!(
        "## 1. Key Findings\n\n\
Based on your consultation context (processed via **{}**), several biomarkers warrant discussion with your physician:\n\n\
| Biomarker | Result | Reference Range | Status | Plain-Language Meaning |\n\
|---|---|---|---|---|\n\
{}\n\n\
- **Summary:** Out-of-range markers indicate elevated glycemic and/or lipid trends over recent weeks rather than a single isolated meal effect. Any personal identifiers in attached records remained masked locally.\n\n\
## 2. Initial Actions (Tindakan Pertama)\n\n\
- **Hydration & Balanced Meals:** Prioritize plain water and balanced meals rich in non-starchy vegetables, soluble fiber (oats, legumes), and lean proteins while avoiding sugar-sweetened beverages before your appointment.\n\
- **Keep Consistent Routine & Log Readings:** Do **not** start, stop, or change any prescription medication doses on your own. If you have a home glucometer or blood pressure cuff, record morning fasting readings to share with your doctor.\n\
- **Confirm Fasting Status:** Note whether your blood sample was drawn after an 8–12 hour fast, as non-fasting samples can influence lipid and glucose interpretation.\n\n\
> **URGENT RED-FLAG WARNING:** Seek immediate urgent or emergency medical care if you develop chest pain or pressure, shortness of breath, extreme thirst with frequent urination, confusion, fruity-smelling breath, persistent vomiting, or severe dizziness.\n\n\
## 3. Doctor Preparation List\n\n\
1. Given my **HbA1c** and **LDL Cholesterol** results, what target ranges are safest for my age, family history, and overall cardiovascular profile?\n\
2. Should we repeat fasting blood work or order follow-up tests (such as a full comprehensive metabolic panel, triglycerides, HDL, or urine albumin-to-creatinine ratio)?\n\
3. Can we address these numbers first with structured nutrition, physical activity, and sleep changes, or do you recommend starting pharmacologic therapy?\n\
4. Are any of my current daily habits, supplements, or medications contributing to these elevated values?\n\
5. How soon should we schedule my next follow-up lab check to track improvement?\n\n\
## 4. XAI Reasoning & Uncertainty\n\n\
- **Evidence Triggers:** {}\n\
- **Confidence Calibration:** **Moderate** — Numeric biomarker deviations from standard adult laboratory reference ranges are clear and reproducible, but a single laboratory snapshot cannot establish a clinical diagnosis without confirmatory testing and physician correlation.\n\
- **Missing Clinical Context & Limitations:** This educational summary does not know your age, biological sex, blood pressure, BMI, family cardiovascular history, current prescription medications or supplements, kidney/liver function, hemoglobinopathies (which can affect HbA1c accuracy), confirmed 8–12 hour fasting status, or prior baseline lab trends. A licensed physician must evaluate these factors before making any diagnosis or treatment decision.\n\n\
## 5. Clinical Evidence & Peer-Reviewed Sources\n\n\
{}\n\n\
_All references above are peer-reviewed medical journals or official clinical practice guidelines. No blogs, commercial health websites, or unverified web articles were used._",
        provider.display_name(),
        biomarker_rows,
        evidence_triggers,
        evidence_sources
    );

    let mut accumulated = String::with_capacity(mock_markdown.len());
    // Stream in realistic ~36-character token chunks with minimal latency (< 10ms/chunk)
    let chars: Vec<char> = mock_markdown.chars().collect();
    for chunk_chars in chars.chunks(36) {
        let delta: String = chunk_chars.iter().collect();
        on_chunk(&delta);
        accumulated.push_str(&delta);
        tokio::time::sleep(Duration::from_millis(6)).await;
    }

    Ok(accumulated)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_cli_args_are_static_and_never_contain_shell_invocations() {
        for provider in ProviderId::ALL {
            let args = cli_args_for_provider(provider);
            assert!(!args.is_empty());
            for arg in args {
                assert_ne!(*arg, "sh");
                assert_ne!(*arg, "-c");
                assert_ne!(*arg, "/C");
            }
        }
    }

    #[test]
    fn test_utf8_chunk_decoder_handles_split_multibyte_boundaries() {
        let original = "HbA1c: 7.8% — µmol/L • Tindakan Pertama ✅";
        let raw_bytes = original.as_bytes();

        let mut decoder = Utf8ChunkDecoder::new();
        let mut full = String::new();
        let mut chunks: Vec<String> = Vec::new();

        // Feed 3 bytes at a time to intentionally split 2-, 3-, and 4-byte UTF-8 sequences
        for slice in raw_bytes.chunks(3) {
            decoder.push_bytes(slice, &mut full, &mut |s| chunks.push(s.to_string()));
        }
        decoder.finish(&mut full, &mut |s| chunks.push(s.to_string()));

        assert_eq!(full, original);
        assert_eq!(chunks.concat(), original);
        assert!(!full.contains('\u{FFFD}'));
    }

    #[test]
    fn test_check_all_providers_returns_four_prd_connectors_fast() {
        let started = Instant::now();
        let statuses = check_all_providers();
        assert_eq!(statuses.len(), 4);
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "Parallel provider health check must complete promptly"
        );

        let ids: Vec<ProviderId> = statuses.iter().map(|s| s.id).collect();
        assert!(ids.contains(&ProviderId::Antigravity));
        assert!(ids.contains(&ProviderId::Claude));
        assert!(ids.contains(&ProviderId::Codex));
        assert!(ids.contains(&ProviderId::Gemini));
    }

    #[tokio::test]
    async fn test_mock_ai_streams_five_section_xai_and_peer_reviewed_analysis() {
        let mut streamed_chunks: Vec<String> = Vec::new();
        let prompt = "Document: sample_lab_report.pdf\nHbA1c: 7.8%\nLDL Cholesterol: 168 mg/dL";

        let full = stream_mock_health_response(ProviderId::Antigravity, prompt, &mut |delta| {
            streamed_chunks.push(delta.to_string());
        })
        .await
        .expect("mock stream should succeed");

        assert!(
            streamed_chunks.len() > 5,
            "Expected incremental token-by-token streaming chunks"
        );
        assert_eq!(streamed_chunks.concat(), full);

        // Verify all 5 mandatory H2 headings
        assert!(full.contains("## 1. Key Findings"));
        assert!(full.contains("## 2. Initial Actions (Tindakan Pertama)"));
        assert!(full.contains("## 3. Doctor Preparation List"));
        assert!(full.contains("## 4. XAI Reasoning & Uncertainty"));
        assert!(full.contains("## 5. Clinical Evidence & Peer-Reviewed Sources"));

        // Verify biomarker extraction & bolding
        assert!(full.contains("**7.8%**"));
        assert!(full.contains("**168 mg/dL**"));
        assert!(full.contains("**HIGH**"));

        // Verify XAI & HCAI transparency elements
        assert!(full.contains("Evidence Triggers"));
        assert!(full.contains("Confidence Calibration"));
        assert!(full.contains("Missing Clinical Context & Limitations"));

        // Verify genuine peer-reviewed journal & official clinical guideline citations
        assert!(full.contains("Diabetes Care"));
        assert!(full.contains("Circulation"));
        assert!(full.contains("PERKENI"));
        assert!(full.contains("American Diabetes Association"));

        // Verify ZERO blog / commercial health site references
        let lower = full.to_ascii_lowercase();
        for forbidden in [
            "healthline",
            "webmd",
            "alodokter",
            "halodoc",
            "medium.com",
            "wikipedia",
            "blogspot",
            "wordpress",
        ] {
            assert!(
                !lower.contains(forbidden),
                "Mock response must never cite forbidden source: {forbidden}"
            );
        }
    }
}
