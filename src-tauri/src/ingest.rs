use std::collections::BTreeMap;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::process::Command;

use lopdf::{Document as LoPdfDocument, Object};
use quick_xml::events::Event;
use quick_xml::Reader;
use uuid::Uuid;
use zip::ZipArchive;

/// RAII guard guaranteeing temporary OCR image files are always deleted immediately
/// after extraction finishes or fails (`Zero leftovers`).
struct TempFileGuard {
    path: PathBuf,
}

impl TempFileGuard {
    fn create(ext: &str, bytes: &[u8]) -> Result<Self, String> {
        let filename = format!("doctorapps-ocr-{}.{}", Uuid::new_v4(), ext);
        let path = std::env::temp_dir().join(filename);
        std::fs::write(&path, bytes)
            .map_err(|e| format!("Failed to write temporary OCR image file: {e}"))?;
        Ok(Self { path })
    }
}

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// Detects and validates supported document formats from a filename.
/// Returns `"pdf"`, `"docx"`, or `"image"`.
pub fn detect_file_type(filename: &str) -> Result<String, String> {
    let trimmed = filename.trim();
    if trimmed.is_empty() {
        return Err("Filename cannot be empty.".to_string());
    }

    let ext = Path::new(trimmed)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .ok_or_else(|| {
            format!(
                "Unsupported file '{}': missing file extension. Supported formats: .pdf, .docx, .png, .jpg, .jpeg.",
                trimmed
            )
        })?;

    match ext.as_str() {
        "pdf" => Ok("pdf".to_string()),
        "docx" => Ok("docx".to_string()),
        "png" | "jpg" | "jpeg" => Ok("image".to_string()),
        other => Err(format!(
            "Unsupported file extension '.{}'. Supported formats: .pdf, .docx, .png, .jpg, .jpeg.",
            other
        )),
    }
}

/// Extracts plain text locally from a file on disk (PDF, DOCX, or PNG/JPG image via local OCR).
pub fn extract_text_from_path(path: &Path) -> Result<String, String> {
    let filename = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| "Invalid file path: missing filename.".to_string())?;
    let _ = detect_file_type(filename)?;
    let bytes =
        std::fs::read(path).map_err(|e| format!("Failed to read file '{}': {e}", filename))?;
    extract_text_from_bytes(filename, &bytes)
}

/// Extracts plain text locally from raw document bytes based on the detected file format.
pub fn extract_text_from_bytes(filename: &str, bytes: &[u8]) -> Result<String, String> {
    let file_type = detect_file_type(filename)?;
    if bytes.is_empty() {
        return Err(format!("Uploaded document '{}' is empty (0 bytes).", filename));
    }

    match file_type.as_str() {
        "pdf" => extract_pdf_bytes(bytes),
        "docx" => extract_docx_bytes(bytes),
        "image" => extract_image_ocr_bytes(filename, bytes),
        _ => Err(format!("Unsupported document category '{}'.", file_type)),
    }
}

/// Extracts text from PDF bytes using `pdf_extract`, with a panic-safe `lopdf` page extractor
/// and low-level PDF text-stream operator fallback so valid text PDFs with unusual font encodings never panic.
fn extract_pdf_bytes(bytes: &[u8]) -> Result<String, String> {
    let header_window = &bytes[..bytes.len().min(1024)];
    if !header_window.windows(5).any(|w| w == b"%PDF-") {
        return Err("Invalid PDF file: missing %PDF header.".to_string());
    }

    // Primary extractor: pdf-extract (wrapped in catch_unwind for font encoding resilience)
    if let Ok(Ok(extracted)) =
        std::panic::catch_unwind(|| pdf_extract::extract_text_from_mem(bytes))
    {
        let cleaned = normalize_extracted_text(&extracted);
        if !cleaned.is_empty() {
            return Ok(cleaned);
        }
    }

    // Fallback 1: lopdf built-in page text extraction
    let doc = LoPdfDocument::load_mem(bytes)
        .map_err(|e| format!("Failed to parse PDF structure locally: {e}"))?;

    let pages: BTreeMap<u32, lopdf::ObjectId> = doc.get_pages();
    let page_numbers: Vec<u32> = pages.keys().copied().collect();

    if !page_numbers.is_empty() {
        if let Ok(Ok(lopdf_text)) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            doc.extract_text(&page_numbers)
        })) {
            let cleaned = normalize_extracted_text(&lopdf_text);
            if !cleaned.is_empty() {
                return Ok(cleaned);
            }
        }
    }

    // Fallback 2: low-level PDF content stream operator scanner (`Tj`, `TJ`, `'`, `"`)
    let mut fallback_buf = String::new();
    for (&_page_num, &page_id) in &pages {
        if let Ok(content_bytes) = doc.get_page_content(page_id) {
            let page_text = extract_text_from_pdf_content_stream(&content_bytes);
            if !page_text.trim().is_empty() {
                if !fallback_buf.is_empty() {
                    fallback_buf.push_str("\n\n");
                }
                fallback_buf.push_str(page_text.trim());
            }
        }
    }

    // Fallback 3: scan all stream objects in case page tree references indirect XObject text streams
    if fallback_buf.trim().is_empty() {
        for obj in doc.objects.values() {
            if let Object::Stream(stream) = obj {
                let raw = stream
                    .decompressed_content()
                    .unwrap_or_else(|_| stream.content.clone());
                let chunk = extract_text_from_pdf_content_stream(&raw);
                if !chunk.trim().is_empty() {
                    if !fallback_buf.is_empty() {
                        fallback_buf.push('\n');
                    }
                    fallback_buf.push_str(chunk.trim());
                }
            }
        }
    }

    let cleaned = normalize_extracted_text(&fallback_buf);
    if cleaned.is_empty() {
        return Err(
            "No machine-readable text was found in this PDF. If this is a scanned image-only PDF, export or screenshot the page as PNG or JPG to run local OCR."
                .to_string(),
        );
    }

    Ok(cleaned)
}

fn extract_text_from_pdf_content_stream(content_bytes: &[u8]) -> String {
    let mut out = String::new();

    if let Ok(content) = lopdf::content::Content::decode(content_bytes) {
        for op in content.operations {
            match op.operator.as_str() {
                "Tj" | "'" | "\"" => {
                    for operand in &op.operands {
                        if let Some(s) = decode_pdf_object_string(operand) {
                            out.push_str(&s);
                        }
                    }
                    if op.operator != "Tj" {
                        out.push('\n');
                    }
                }
                "TJ" => {
                    for operand in &op.operands {
                        if let Object::Array(items) = operand {
                            for item in items {
                                match item {
                                    Object::String(_, _) => {
                                        if let Some(s) = decode_pdf_object_string(item) {
                                            out.push_str(&s);
                                        }
                                    }
                                    Object::Integer(offset) if *offset < -120 => {
                                        if !out.ends_with(' ') && !out.ends_with('\n') {
                                            out.push(' ');
                                        }
                                    }
                                    Object::Real(offset) if *offset < -120.0 => {
                                        if !out.ends_with(' ') && !out.ends_with('\n') {
                                            out.push(' ');
                                        }
                                    }
                                    _ => {}
                                }
                            }
                        }
                    }
                }
                "Td" | "TD" | "T*" | "ET" => {
                    if !out.is_empty() && !out.ends_with('\n') {
                        out.push('\n');
                    }
                }
                _ => {}
            }
        }
    }

    out
}

fn decode_pdf_object_string(obj: &Object) -> Option<String> {
    if let Object::String(bytes, _) = obj {
        if bytes.len() >= 2 && bytes[0] == 0xFE && bytes[1] == 0xFF {
            // UTF-16BE string
            let u16_iter = bytes[2..]
                .chunks_exact(2)
                .map(|pair| u16::from_be_bytes([pair[0], pair[1]]));
            return Some(String::from_utf16_lossy(&u16_iter.collect::<Vec<u16>>()));
        }
        if let Ok(utf8) = std::str::from_utf8(bytes) {
            return Some(utf8.to_string());
        }
        // Fallback ISO-8859-1 / WinAnsi byte mapping
        let latin1: String = bytes.iter().map(|&b| b as char).collect();
        return Some(latin1);
    }
    None
}

/// Extracts structured plain text from `.docx` archives (`word/document.xml`, plus headers/footers),
/// preserving paragraphs (`<w:p>`) and table structure (`<w:tr>`, `<w:tc>` with pipe separators).
fn extract_docx_bytes(bytes: &[u8]) -> Result<String, String> {
    let cursor = Cursor::new(bytes);
    let mut archive = ZipArchive::new(cursor)
        .map_err(|e| format!("Invalid DOCX archive (failed to open ZIP container): {e}"))?;

    let mut xml_parts_order: Vec<String> = Vec::new();
    let mut has_main_document = false;

    for idx in 0..archive.len() {
        if let Ok(file) = archive.by_index(idx) {
            let name = file.name().to_string();
            if name == "word/document.xml" {
                has_main_document = true;
            } else if name.starts_with("word/header") && name.ends_with(".xml") {
                xml_parts_order.push(name);
            }
        }
    }

    if !has_main_document {
        return Err("Invalid DOCX file: missing 'word/document.xml'.".to_string());
    }

    xml_parts_order.sort();
    xml_parts_order.push("word/document.xml".to_string());

    let mut footer_parts: Vec<String> = Vec::new();
    for idx in 0..archive.len() {
        if let Ok(file) = archive.by_index(idx) {
            let name = file.name().to_string();
            if name.starts_with("word/footer") && name.ends_with(".xml") {
                footer_parts.push(name);
            }
        }
    }
    footer_parts.sort();
    xml_parts_order.extend(footer_parts);

    let mut sections = Vec::new();
    for part_name in xml_parts_order {
        if let Ok(mut entry) = archive.by_name(&part_name) {
            let mut xml_content = String::new();
            entry
                .read_to_string(&mut xml_content)
                .map_err(|e| format!("Failed reading '{}' in DOCX: {e}", part_name))?;
            let text = parse_docx_xml(&xml_content)?;
            if !text.trim().is_empty() {
                sections.push(text);
            }
        }
    }

    let combined = normalize_extracted_text(&sections.join("\n\n"));
    if combined.is_empty() {
        return Err("The uploaded DOCX document contains no extractable text.".to_string());
    }
    Ok(combined)
}

fn parse_docx_xml(xml: &str) -> Result<String, String> {
    let mut reader = Reader::from_str(xml);
    let mut in_text_run = false;
    let mut table_row_depth = 0usize;
    let mut table_cell_depth = 0usize;

    let mut lines: Vec<String> = Vec::new();
    let mut current_para = String::new();
    let mut current_cell_paras: Vec<String> = Vec::new();
    let mut current_row_cells: Vec<String> = Vec::new();

    loop {
        match reader.read_event() {
            Ok(Event::Start(ref e)) => {
                match e.local_name().as_ref() {
                    b"t" => in_text_run = true,
                    b"tr" => {
                        table_row_depth += 1;
                        if table_row_depth == 1 {
                            current_row_cells.clear();
                        }
                    }
                    b"tc" => {
                        table_cell_depth += 1;
                        if table_cell_depth == 1 {
                            current_cell_paras.clear();
                            current_para.clear();
                        }
                    }
                    b"p" => {
                        current_para.clear();
                    }
                    b"tab" => {
                        current_para.push('\t');
                    }
                    b"br" | b"cr" => {
                        current_para.push('\n');
                    }
                    _ => {}
                }
            }
            Ok(Event::Empty(ref e)) => match e.local_name().as_ref() {
                b"tab" => current_para.push('\t'),
                b"br" | b"cr" => current_para.push('\n'),
                _ => {}
            },
            Ok(Event::End(ref e)) => match e.local_name().as_ref() {
                b"t" => in_text_run = false,
                b"p" => {
                    let trimmed = current_para.trim();
                    if table_cell_depth > 0 {
                        if !trimmed.is_empty() {
                            current_cell_paras.push(trimmed.replace('\n', " "));
                        }
                    } else if !trimmed.is_empty() {
                        lines.push(current_para.trim_end().to_string());
                    }
                    current_para.clear();
                }
                b"tc" => {
                    if table_cell_depth == 1 {
                        if !current_para.trim().is_empty() {
                            current_cell_paras.push(current_para.trim().replace('\n', " "));
                            current_para.clear();
                        }
                        current_row_cells.push(current_cell_paras.join(" "));
                        current_cell_paras.clear();
                    }
                    table_cell_depth = table_cell_depth.saturating_sub(1);
                }
                b"tr" => {
                    if table_row_depth == 1 {
                        if current_row_cells.iter().any(|c| !c.trim().is_empty()) {
                            lines.push(current_row_cells.join(" | "));
                        }
                        current_row_cells.clear();
                    }
                    table_row_depth = table_row_depth.saturating_sub(1);
                }
                _ => {}
            },
            Ok(Event::Text(e)) => {
                if in_text_run {
                    let decoded = e
                        .unescape()
                        .map(|cow| cow.into_owned())
                        .unwrap_or_else(|_| String::from_utf8_lossy(e.as_ref()).into_owned());
                    current_para.push_str(&decoded);
                }
            }
            Ok(Event::CData(e)) => {
                if in_text_run {
                    current_para.push_str(&String::from_utf8_lossy(e.as_ref()));
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => {
                return Err(format!("Failed to parse DOCX XML structure: {e}"));
            }
            _ => {}
        }
    }

    if !current_para.trim().is_empty() {
        lines.push(current_para.trim().to_string());
    }

    Ok(lines.join("\n"))
}


/// Inline macOS Vision OCR Swift script invoked via `Command::new("/usr/bin/swift")`
/// with the temporary image path passed strictly as `CommandLine.arguments[1]` (never shell-interpolated).
#[cfg(target_os = "macos")]
const VISION_OCR_SWIFT_SCRIPT: &str = r#"
import Foundation
import Vision

guard CommandLine.arguments.count > 1 else {
    fputs("Missing image path argument\n", stderr)
    exit(2)
}

let imagePath = CommandLine.arguments[1]
let imageURL = URL(fileURLWithPath: imagePath)

struct TextBox {
    let text: String
    let minX: CGFloat
    let midY: CGFloat
}

func recognize(level: VNRequestTextRecognitionLevel) throws -> [TextBox] {
    let request = VNRecognizeTextRequest()
    request.recognitionLevel = level
    request.usesLanguageCorrection = (level == .accurate)
    let handler = VNImageRequestHandler(url: imageURL, options: [:])
    try handler.perform([request])
    let observations = request.results ?? []
    return observations.compactMap { obs in
        guard let top = obs.topCandidates(1).first else { return nil }
        let trimmed = top.string.trimmingCharacters(in: .whitespacesAndNewlines)
        if trimmed.isEmpty { return nil }
        let box = obs.boundingBox
        return TextBox(text: trimmed, minX: box.minX, midY: box.midY)
    }
}

var boxes: [TextBox] = []
var lastError: Error? = nil

for level: VNRequestTextRecognitionLevel in [.accurate, .fast] {
    do {
        let result = try recognize(level: level)
        if !result.isEmpty {
            boxes = result
            lastError = nil
            break
        }
    } catch {
        lastError = error
    }
}

if boxes.isEmpty {
    if let err = lastError {
        fputs("Vision OCR error: \(err.localizedDescription)\n", stderr)
        exit(3)
    }
    exit(0)
}

// Sort top-to-bottom (Vision origin is bottom-left, so higher midY is nearer top of page)
let sortedByY = boxes.sorted { $0.midY > $1.midY }
var rows: [[TextBox]] = []
let rowTolerance: CGFloat = 0.014

for item in sortedByY {
    if let lastRow = rows.last, let anchor = lastRow.first, abs(anchor.midY - item.midY) <= rowTolerance {
        rows[rows.count - 1].append(item)
    } else {
        rows.append([item])
    }
}

let formattedLines = rows.map { row in
    row.sorted { $0.minX < $1.minX }.map { $0.text }.joined(separator: "   ")
}

print(formattedLines.joined(separator: "\n"))
"#;

/// Runs local OCR on PNG/JPG bytes using a random UUID temp file that is unconditionally deleted afterwards.
fn extract_image_ocr_bytes(filename: &str, bytes: &[u8]) -> Result<String, String> {
    let safe_ext = match Path::new(filename)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .as_deref()
    {
        Some("png") => "png",
        Some("jpg") => "jpg",
        Some("jpeg") => "jpeg",
        _ => "png",
    };

    let guard = TempFileGuard::create(safe_ext, bytes)?;
    run_local_ocr_on_temp_file(&guard.path)
}

fn run_local_ocr_on_temp_file(image_path: &Path) -> Result<String, String> {
    let mut engine_notes: Vec<String> = Vec::new();

    #[cfg(target_os = "macos")]
    {
        let swift_bin = Path::new("/usr/bin/swift");
        if swift_bin.is_file() {
            let cache_dir = PathBuf::from("/tmp/doctorapps-swift-cache");
            let _ = std::fs::create_dir_all(&cache_dir);

            match Command::new(swift_bin)
                .arg("-module-cache-path")
                .arg(&cache_dir)
                .arg("-e")
                .arg(VISION_OCR_SWIFT_SCRIPT)
                .arg(image_path)
                .output()
            {
                Ok(output) if output.status.success() => {
                    let text =
                        normalize_extracted_text(&String::from_utf8_lossy(&output.stdout));
                    if !text.is_empty() {
                        return Ok(text);
                    }
                    engine_notes.push(
                        "macOS Vision OCR completed cleanly but detected no readable text in the image."
                            .to_string(),
                    );
                }
                Ok(output) => {
                    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
                    engine_notes.push(format!(
                        "macOS Vision OCR unavailable ({})",
                        if stderr.is_empty() {
                            format!("exit status {}", output.status)
                        } else {
                            stderr
                        }
                    ));
                }
                Err(e) => {
                    engine_notes.push(format!("Failed to invoke macOS Vision helper: {e}"));
                }
            }
        }
    }

    if let Some(tesseract_bin) = find_tesseract_binary() {
        match Command::new(&tesseract_bin)
            .arg(image_path)
            .arg("stdout")
            .output()
        {
            Ok(output) if output.status.success() => {
                let text = normalize_extracted_text(&String::from_utf8_lossy(&output.stdout));
                if !text.is_empty() {
                    return Ok(text);
                }
                return Err(
                    "Local OCR scanned the image successfully, but no readable text was detected. Please upload a clearer, higher-contrast image."
                        .to_string(),
                );
            }
            Ok(output) => {
                let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
                engine_notes.push(format!(
                    "Tesseract OCR failed ({})",
                    if stderr.is_empty() {
                        format!("exit status {}", output.status)
                    } else {
                        stderr
                    }
                ));
            }
            Err(e) => {
                engine_notes.push(format!("Failed to launch Tesseract OCR: {e}"));
            }
        }
    } else if engine_notes.is_empty() {
        engine_notes.push("Tesseract OCR binary ('tesseract') was not found.".to_string());
    }

    // If Vision ran cleanly and merely found no text on a blank image, report that clearly
    if engine_notes
        .iter()
        .any(|n| n.contains("detected no readable text"))
    {
        return Err(
            "Local OCR scanned the image, but no readable text was detected. Please ensure the lab report photo or scan is sharp and upright."
                .to_string(),
        );
    }

    Err(format!(
        "Local image OCR could not extract text ({}). On macOS, native Apple Vision OCR runs automatically in desktop mode; you can also install Tesseract (`brew install tesseract`) for offline CLI OCR fallback.",
        engine_notes.join("; ")
    ))
}

fn find_tesseract_binary() -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();

    if let Ok(path_var) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_var) {
            candidates.push(dir.join("tesseract"));
            #[cfg(target_os = "windows")]
            candidates.push(dir.join("tesseract.exe"));
        }
    }

    for fixed in [
        "/opt/homebrew/bin/tesseract",
        "/usr/local/bin/tesseract",
        "/usr/bin/tesseract",
    ] {
        candidates.push(PathBuf::from(fixed));
    }

    if let Ok(home) = std::env::var("HOME") {
        candidates.push(PathBuf::from(home).join(".local/bin/tesseract"));
    }

    candidates.into_iter().find(|p| p.is_file())
}

fn normalize_extracted_text(raw: &str) -> String {
    let normalized_newlines = raw.replace("\r\n", "\n").replace('\r', "\n");
    let mut output_lines: Vec<String> = Vec::new();
    let mut blank_streak = 0usize;

    for line in normalized_newlines.lines() {
        let cleaned_line = line.trim_end();
        if cleaned_line.trim().is_empty() {
            blank_streak += 1;
            if blank_streak <= 1 && !output_lines.is_empty() {
                output_lines.push(String::new());
            }
        } else {
            blank_streak = 0;
            output_lines.push(cleaned_line.to_string());
        }
    }

    output_lines.join("\n").trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use lopdf::content::{Content, Operation};
    use lopdf::{dictionary, Stream};
    use std::io::Write;
    use zip::write::SimpleFileOptions;
    use zip::ZipWriter;

    fn build_minimal_valid_pdf(lines: &[&str]) -> Vec<u8> {
        let mut doc = LoPdfDocument::with_version("1.4");
        let pages_id = doc.new_object_id();
        let font_id = doc.add_object(dictionary! {
            "Type" => "Font",
            "Subtype" => "Type1",
            "BaseFont" => "Helvetica",
        });
        let resources_id = doc.add_object(dictionary! {
            "Font" => dictionary! {
                "F1" => font_id,
            },
        });

        let mut operations = vec![
            Operation::new("BT", vec![]),
            Operation::new("Tf", vec!["F1".into(), 12.into()]),
            Operation::new("Td", vec![50.into(), 750.into()]),
        ];

        for (idx, line) in lines.iter().enumerate() {
            if idx > 0 {
                operations.push(Operation::new("Td", vec![0.into(), (-18).into()]));
            }
            operations.push(Operation::new(
                "Tj",
                vec![Object::string_literal(*line)],
            ));
        }
        operations.push(Operation::new("ET", vec![]));

        let content = Content { operations };
        let content_stream = Stream::new(dictionary! {}, content.encode().expect("encode pdf ops"));
        let content_id = doc.add_object(content_stream);

        let page_id = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "Contents" => content_id,
            "Resources" => resources_id,
            "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
        });

        let pages = dictionary! {
            "Type" => "Pages",
            "Kids" => vec![page_id.into()],
            "Count" => 1,
        };
        doc.objects.insert(pages_id, Object::Dictionary(pages));

        let catalog_id = doc.add_object(dictionary! {
            "Type" => "Catalog",
            "Pages" => pages_id,
        });
        doc.trailer.set("Root", catalog_id);

        let mut out = Vec::new();
        doc.save_to(&mut out).expect("save minimal pdf");
        out
    }

    fn build_minimal_valid_docx(document_xml: &str) -> Vec<u8> {
        let mut cursor = Cursor::new(Vec::new());
        {
            let mut zip = ZipWriter::new(&mut cursor);
            let opts = SimpleFileOptions::default();
            zip.start_file("[Content_Types].xml", opts)
                .expect("start content types");
            zip.write_all(
                br#"<?xml version="1.0" encoding="UTF-8"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="xml" ContentType="application/xml"/>
</Types>"#,
            )
            .expect("write content types");

            zip.start_file("word/document.xml", opts)
                .expect("start word/document.xml");
            zip.write_all(document_xml.as_bytes())
                .expect("write word/document.xml");
            zip.finish().expect("finish docx zip");
        }
        cursor.into_inner()
    }

    #[test]
    fn test_detect_file_type_supports_prd_formats_and_rejects_others() {
        assert_eq!(detect_file_type("cbc_report.pdf").unwrap(), "pdf");
        assert_eq!(detect_file_type("LAB_RESULTS.PDF").unwrap(), "pdf");
        assert_eq!(detect_file_type("clinical_notes.docx").unwrap(), "docx");
        assert_eq!(detect_file_type("scanned_lab.png").unwrap(), "image");
        assert_eq!(detect_file_type("photo.JPG").unwrap(), "image");
        assert_eq!(detect_file_type("photo.jpeg").unwrap(), "image");

        assert!(detect_file_type("malware.exe").is_err());
        assert!(detect_file_type("spreadsheet.xlsx").is_err());
        assert!(detect_file_type("no_extension").is_err());
        assert!(detect_file_type("   ").is_err());
    }

    #[test]
    fn test_extract_pdf_bytes_and_path() {
        let pdf_bytes = build_minimal_valid_pdf(&[
            "Patient Name: Budi Santoso",
            "HbA1c: 7.8% (Ref: 4.0 - 5.6%)",
            "LDL Cholesterol: 168 mg/dL",
        ]);

        let text = extract_text_from_bytes("sample_lab_report.pdf", &pdf_bytes)
            .expect("PDF extraction must succeed");
        assert!(text.contains("Budi Santoso"));
        assert!(text.contains("HbA1c: 7.8%"));
        assert!(text.contains("LDL Cholesterol: 168 mg/dL"));

        let temp_pdf = std::env::temp_dir().join(format!("test-lab-{}.pdf", Uuid::new_v4()));
        std::fs::write(&temp_pdf, &pdf_bytes).expect("write temp pdf");
        let path_text = extract_text_from_path(&temp_pdf).expect("extract_text_from_path");
        let _ = std::fs::remove_file(&temp_pdf);
        assert!(path_text.contains("HbA1c: 7.8%"));
    }

    #[test]
    fn test_extract_docx_preserves_paragraphs_tables_and_entities() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:body>
    <w:p><w:r><w:t>Patient Name: Budi Santoso</w:t></w:r></w:p>
    <w:p><w:r><w:t>Clinical Assessment &amp; Fasting Lipid Panel</w:t></w:r></w:p>
    <w:tbl>
      <w:tr>
        <w:tc><w:p><w:r><w:t>Biomarker</w:t></w:r></w:p></w:tc>
        <w:tc><w:p><w:r><w:t>Result</w:t></w:r></w:p></w:tc>
        <w:tc><w:p><w:r><w:t>Reference</w:t></w:r></w:p></w:tc>
      </w:tr>
      <w:tr>
        <w:tc><w:p><w:r><w:t>LDL Cholesterol</w:t></w:r></w:p></w:tc>
        <w:tc><w:p><w:r><w:t>168 mg/dL</w:t></w:r></w:p></w:tc>
        <w:tc><w:p><w:r><w:t>&lt; 100 mg/dL</w:t></w:r></w:p></w:tc>
      </w:tr>
    </w:tbl>
  </w:body>
</w:document>"#;

        let docx_bytes = build_minimal_valid_docx(xml);
        let extracted = extract_text_from_bytes("prescription.docx", &docx_bytes)
            .expect("DOCX extraction must succeed");

        assert!(extracted.contains("Patient Name: Budi Santoso"));
        assert!(extracted.contains("Clinical Assessment & Fasting Lipid Panel"));
        assert!(extracted.contains("LDL Cholesterol | 168 mg/dL | < 100 mg/dL"));
    }

    #[test]
    fn test_temp_file_guard_leaves_zero_leftovers() {
        let created_path = {
            let guard = TempFileGuard::create("png", b"fake-png-bytes").expect("create temp guard");
            assert!(guard.path.exists());
            guard.path.clone()
        };
        assert!(
            !created_path.exists(),
            "Temporary OCR file must be deleted immediately on drop"
        );
    }
}
