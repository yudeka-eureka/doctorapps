import type { ConversationDetail } from './types';
import { printWindow } from './ipc';
import {
  escapeHtml,
  parseAndClassifyCitations,
  parseStructuredHealthSections,
  renderMarkdown,
  type CitationEntry
} from './markdown';

export const BRIEF_MEDICAL_DISCLAIMER =
  'Educational & Consultation-Preparation Purpose Only: This brief is generated to help organize health questions and laboratory information for a physician visit. It is NOT a medical diagnosis, clinical judgment, or treatment prescription. Always verify all Initial Actions (Tindakan Pertama) and lab interpretations with a licensed physician or qualified healthcare professional. Seek immediate emergency care for urgent or worsening symptoms.';

function slugifyTitle(title: string): string {
  const slug = title
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, '-')
    .replace(/^-+|-+$/g, '')
    .slice(0, 48);
  return slug || 'consultation';
}

function ensureMarkdownDisclaimer(markdown: string): string {
  if (/not a (?:medical )?diagnosis/i.test(markdown)) {
    return markdown;
  }
  return `${markdown.trim()}\n\n---\n\n> **Medical Disclaimer:** ${BRIEF_MEDICAL_DISCLAIMER}\n`;
}

/**
 * Formats a ConversationDetail into a standalone Doctor Visit Brief Markdown document
 * preserving all 5 clinical + XAI + Peer-Reviewed Evidence sections.
 */
export function formatConversationAsBriefMarkdown(conversation: ConversationDetail): string {
  const generatedAt = new Date().toLocaleString();
  const lines: string[] = [
    `# Doctor Visit Brief: ${conversation.title || 'Health Consultation'}`,
    '',
    `- **Generated:** ${generatedAt}`,
    `- **Privacy Architecture:** Local-First Encrypted Storage • PII/PHI Pre-Send Scrubbing`,
    `- **Evidence Standard:** XAI Explainability • Peer-Reviewed Medical Journals & Official Clinical Guidelines (No Blogs)`,
    ''
  ];

  if (conversation.documents.length > 0) {
    lines.push('### Attached Lab & Clinical Documents');
    for (const doc of conversation.documents) {
      const piiCount = doc.redactions.reduce((sum, r) => sum + (r.count || 1), 0);
      lines.push(
        `- **${doc.filename}** (${doc.fileType.toUpperCase()}, ${doc.charCount.toLocaleString()} chars, ${piiCount} PII items masked)`
      );
    }
    lines.push('');
  }

  const assistantMessages = conversation.messages.filter((m) => m.role === 'assistant');
  const latestAssistant =
    assistantMessages.length > 0 ? assistantMessages[assistantMessages.length - 1] : null;

  if (latestAssistant) {
    lines.push(latestAssistant.content.trim());
    lines.push('');
  }

  if (conversation.messages.length > 2) {
    lines.push('## Consultation Thread Summary');
    lines.push('');
    for (const msg of conversation.messages) {
      if (msg === latestAssistant) continue;
      const speaker =
        msg.role === 'user'
          ? 'Patient Question'
          : `Assistant Summary (${msg.provider ?? 'AI'})`;
      lines.push(`### ${speaker}`);
      lines.push(msg.content.trim());
      lines.push('');
    }
  }

  return ensureMarkdownDisclaimer(lines.join('\n'));
}

/**
 * Triggers a clean browser/WebView `.md` file download for the Doctor Visit Brief.
 */
export function downloadMarkdownBrief(title: string, markdown: string): void {
  if (typeof document === 'undefined') return;

  const datePart = new Date().toISOString().slice(0, 10);
  const filename = `doctor-visit-brief-${slugifyTitle(title)}-${datePart}.md`;
  const finalContent = ensureMarkdownDisclaimer(markdown);

  const blob = new Blob([finalContent], { type: 'text/markdown;charset=utf-8' });
  const url = URL.createObjectURL(blob);

  const anchor = document.createElement('a');
  anchor.href = url;
  anchor.download = filename;
  anchor.style.display = 'none';
  document.body.appendChild(anchor);
  anchor.click();

  setTimeout(() => {
    if (anchor.parentNode) {
      anchor.parentNode.removeChild(anchor);
    }
    URL.revokeObjectURL(url);
  }, 500);
}

function renderPrintableCitations(citations: CitationEntry[]): string {
  const rows = citations
    .map((entry) => {
      const idChip = entry.identifier
        ? `<span class="print-cite-id">${escapeHtml(entry.identifier)}</span>`
        : '';
      return `
        <li class="print-cite-item print-cite-${entry.tier}">
          <div class="print-cite-meta">
            <span class="print-cite-badge print-cite-badge-${entry.tier}">${escapeHtml(entry.tierLabel)}</span>
            ${idChip}
          </div>
          <div class="print-cite-body">${entry.html}</div>
        </li>
      `;
    })
    .join('');

  return `
    <ul class="print-cite-list">${rows}</ul>
    <p class="print-cite-policy">Rujukan mengutamakan jurnal medis peer-reviewed dan pedoman klinis resmi — bukan blog.</p>
  `;
}

function buildPrintableBriefBodyHtml(markdown: string): string {
  const parsed = parseStructuredHealthSections(markdown);
  if (!parsed.hasStructuredSections) {
    return `<div class="brief-freeform">${renderMarkdown(markdown)}</div>`;
  }

  const parts: string[] = [];
  if (parsed.introHtml) {
    parts.push(`<div class="brief-intro">${parsed.introHtml}</div>`);
  }

  for (const section of parsed.sections) {
    let bodyContent = section.html;

    if (section.kind === 'doctor_prep' && section.checklistItems.length > 0) {
      const checklistHtml = section.checklistItems
        .map(
          (item) =>
            `<li class="print-check-item"><span class="print-checkbox" aria-hidden="true"></span><div class="print-check-text">${item.html}</div></li>`
        )
        .join('');
      bodyContent = `${section.preambleHtml}<ul class="print-checklist">${checklistHtml}</ul>${section.postambleHtml}`;
    } else if (section.kind === 'clinical_sources') {
      const citations =
        section.citations.length > 0
          ? section.citations
          : parseAndClassifyCitations(section.rawMarkdown);
      if (citations.length > 0) {
        bodyContent = renderPrintableCitations(citations);
      } else {
        bodyContent = `${section.html}<p class="print-cite-policy">Rujukan mengutamakan jurnal medis peer-reviewed dan pedoman klinis resmi — bukan blog.</p>`;
      }
    }

    parts.push(`
      <section class="print-card print-card-${section.kind}">
        <div class="print-card-header">
          <span class="print-card-num">${escapeHtml(section.numberLabel)}</span>
          <div>
            <h2 class="print-card-title">${escapeHtml(section.title)}</h2>
            <p class="print-card-sub">${escapeHtml(section.subtitle)}</p>
          </div>
        </div>
        <div class="print-card-body">${bodyContent}</div>
      </section>
    `);
  }

  if (parsed.outroHtml) {
    parts.push(`<div class="brief-outro">${parsed.outroHtml}</div>`);
  }

  return parts.join('\n');
}

/**
 * Renders a crisp clinical printable document with all 5 sections (Key Findings, Initial Actions,
 * Doctor Preparation List, XAI Reasoning & Uncertainty, Clinical Evidence & Peer-Reviewed Sources)
 * plus clinical header & mandatory medical disclaimer, and triggers native print / Save-as-PDF.
 */
export async function printDoctorBriefPdf(title: string, markdown: string): Promise<void> {
  if (typeof document === 'undefined' || typeof window === 'undefined') return;

  const safeTitle = escapeHtml(title || 'Doctor Visit Brief');
  const generatedDate = escapeHtml(
    new Date().toLocaleString(undefined, {
      year: 'numeric',
      month: 'short',
      day: 'numeric',
      hour: '2-digit',
      minute: '2-digit'
    })
  );
  const bodyHtml = buildPrintableBriefBodyHtml(markdown);
  const safeDisclaimer = escapeHtml(BRIEF_MEDICAL_DISCLAIMER);

  const PRINT_ROOT_ID = 'kda-print-root';
  const PRINT_STYLE_ID = 'kda-print-style';
  const printCss = `
    @page {
      size: A4;
      margin: 15mm 14mm;
    }
    #kda-print-root * {
      box-sizing: border-box;
    }
    #kda-print-root {
      margin: 0;
      padding: 0;
      font-family: "Plus Jakarta Sans Variable", "Plus Jakarta Sans", -apple-system, BlinkMacSystemFont, "Segoe UI", Helvetica, Arial, sans-serif;
      color: #171d19;
      background: #ffffff;
      font-size: 10pt;
      line-height: 1.55;
      -webkit-print-color-adjust: exact;
      print-color-adjust: exact;
    }
    .clinical-header {
      display: flex;
      justify-content: space-between;
      align-items: flex-start;
      gap: 16px;
      padding-bottom: 12px;
      margin-bottom: 16px;
      border-bottom: 2px solid #006c46;
    }
    .brand-kicker {
      font-size: 8pt;
      font-weight: 700;
      text-transform: uppercase;
      letter-spacing: 0.08em;
      color: #006c46;
      margin: 0 0 4px 0;
    }
    .doc-title {
      font-size: 15.5pt;
      font-weight: 700;
      color: #171d19;
      margin: 0;
      line-height: 1.25;
    }
    .meta-box {
      text-align: right;
      font-size: 8.5pt;
      color: #404943;
      flex-shrink: 0;
    }
    .privacy-pill {
      display: inline-block;
      margin-top: 4px;
      padding: 2px 9px;
      border-radius: 999px;
      background: #e8f5ec;
      border: 1px solid #9ed8b6;
      color: #00522f;
      font-weight: 600;
      font-size: 7.5pt;
    }
    .print-card {
      border: 1px solid #c0c9c1;
      border-radius: 12px;
      margin-bottom: 13px;
      overflow: hidden;
      break-inside: avoid-page;
    }
    .print-card-findings { border-left: 4px solid #006c46; }
    .print-card-actions { border-left: 4px solid #b45309; }
    .print-card-doctor_prep { border-left: 4px solid #3b6471; }
    .print-card-xai_reasoning { border-left: 4px solid #5e5ce6; }
    .print-card-clinical_sources { border-left: 4px solid #3b6471; }
    .print-card-header {
      display: flex;
      align-items: center;
      gap: 10px;
      padding: 9px 14px;
      background: #f2f7f3;
      border-bottom: 1px solid #dee4de;
    }
    .print-card-num {
      display: inline-flex;
      align-items: center;
      justify-content: center;
      width: 26px;
      height: 26px;
      border-radius: 8px;
      font-weight: 700;
      font-size: 8.5pt;
      background: #dee4de;
      color: #171d19;
      flex-shrink: 0;
    }
    .print-card-findings .print-card-num { background: #d0e8d6; color: #00522f; }
    .print-card-actions .print-card-num { background: #ffedd5; color: #9a3412; }
    .print-card-doctor_prep .print-card-num { background: #bee9f8; color: #001c38; }
    .print-card-xai_reasoning .print-card-num { background: #e8e6ff; color: #3730a3; }
    .print-card-clinical_sources .print-card-num { background: #bee9f8; color: #001f27; }
    .print-card-title {
      margin: 0;
      font-size: 11pt;
      font-weight: 700;
      color: #171d19;
    }
    .print-card-sub {
      margin: 1px 0 0 0;
      font-size: 8.2pt;
      color: #404943;
    }
    .print-card-body {
      padding: 11px 14px;
    }
    .md-h1, .md-h2, .md-h3, .md-h4 {
      color: #171d19;
      margin: 9px 0 5px 0;
    }
    .md-h1 { font-size: 13.5pt; }
    .md-h2 { font-size: 11.5pt; }
    .md-h3 { font-size: 10pt; }
    .md-p { margin: 0 0 7px 0; }
    .md-ul, .md-ol { margin: 5px 0 9px 20px; padding: 0; }
    .md-li { margin-bottom: 4px; }
    .md-table-wrap {
      margin: 8px 0 10px 0;
      overflow-x: visible;
    }
    .md-table {
      width: 100%;
      border-collapse: collapse;
      font-size: 9pt;
    }
    .md-table th, .md-table td {
      border: 1px solid #c0c9c1;
      padding: 6px 8px;
      vertical-align: top;
    }
    .md-table th {
      background: #e9efe9;
      font-weight: 700;
      color: #171d19;
    }
    .md-tr-abnormal td { background: #fffbeb; }
    .md-tr-critical td { background: #fef2f2; }
    .md-badge {
      display: inline-block;
      padding: 1px 6px;
      border-radius: 999px;
      font-size: 7.8pt;
      font-weight: 700;
      letter-spacing: 0.03em;
    }
    .md-badge-critical { background: #ffdad6; color: #93000a; border: 1px solid #ffb4ab; }
    .md-badge-high { background: #ffedd5; color: #9a3412; border: 1px solid #fdba74; }
    .md-badge-low { background: #bee9f8; color: #004785; border: 1px solid #93c5fd; }
    .md-badge-normal { background: #d1fae5; color: #065f46; border: 1px solid #6ee7b7; }
    .md-redacted-pill {
      display: inline-block;
      padding: 0 5px;
      border-radius: 4px;
      background: #e9efe9;
      border: 1px solid #c0c9c1;
      font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
      font-size: 8.2pt;
      color: #404943;
    }
    .md-callout {
      margin: 8px 0;
      padding: 8px 12px;
      border-radius: 8px;
      border-left: 4px solid #006c46;
      background: #ecf6ef;
    }
    .md-callout-urgent {
      border-left-color: #ba1a1a;
      background: #ffdad6;
    }
    .md-callout-title {
      font-weight: 700;
      color: #93000a;
      font-size: 9pt;
      margin-bottom: 3px;
    }
    .print-checklist {
      list-style: none;
      margin: 6px 0;
      padding: 0;
    }
    .print-check-item {
      display: flex;
      align-items: flex-start;
      gap: 9px;
      padding: 6px 0;
      border-bottom: 1px dashed #dee4de;
    }
    .print-check-item:last-child { border-bottom: none; }
    .print-checkbox {
      width: 13px;
      height: 13px;
      margin-top: 3px;
      border: 1.5px solid #3b6471;
      border-radius: 3px;
      flex-shrink: 0;
    }
    .print-cite-list {
      list-style: none;
      margin: 0;
      padding: 0;
      display: flex;
      flex-direction: column;
      gap: 8px;
    }
    .print-cite-item {
      padding: 8px 10px;
      border-radius: 8px;
      border: 1px solid #dee4de;
      background: #fafdfa;
    }
    .print-cite-blocked_blog {
      background: #fef2f2;
      border-color: #fca5a5;
    }
    .print-cite-unverified {
      background: #fffbeb;
      border-color: #fde68a;
    }
    .print-cite-meta {
      display: flex;
      flex-wrap: wrap;
      align-items: center;
      gap: 6px;
      margin-bottom: 4px;
    }
    .print-cite-badge {
      display: inline-block;
      padding: 1px 7px;
      border-radius: 999px;
      font-size: 7.5pt;
      font-weight: 700;
    }
    .print-cite-badge-journal { background: #d0e8d6; color: #00522f; }
    .print-cite-badge-guideline { background: #bee9f8; color: #00315c; }
    .print-cite-badge-unverified { background: #fef3c7; color: #92400e; }
    .print-cite-badge-blocked_blog { background: #ffdad6; color: #93000a; }
    .print-cite-id {
      font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
      font-size: 7.5pt;
      color: #404943;
      background: #e9efe9;
      padding: 1px 6px;
      border-radius: 4px;
    }
    .print-cite-body {
      font-size: 9pt;
      color: #171d19;
    }
    .print-cite-policy {
      margin: 9px 0 0 0;
      font-size: 8pt;
      font-style: italic;
      color: #404943;
    }
    .notes-box {
      margin-top: 14px;
      padding: 10px 14px;
      border: 1px dashed #707972;
      border-radius: 10px;
      min-height: 66px;
      break-inside: avoid-page;
    }
    .notes-label {
      font-size: 8.2pt;
      font-weight: 700;
      text-transform: uppercase;
      letter-spacing: 0.05em;
      color: #404943;
    }
    .disclaimer-footer {
      margin-top: 14px;
      padding: 10px 12px;
      border-radius: 10px;
      background: #fff8e1;
      border: 1px solid #ffe082;
      color: #5d4037;
      font-size: 8.3pt;
      line-height: 1.45;
      break-inside: avoid-page;
    }
    @media screen {
      #kda-print-root { display: none !important; }
    }
    @media print {
      html, body {
        height: auto !important;
        overflow: visible !important;
        background: #ffffff !important;
      }
      body > *:not(#kda-print-root) { display: none !important; }
      #kda-print-root { display: block !important; }
    }
`;
  const printBodyHtml = `
  <header class="clinical-header">
    <div>
      <p class="brand-kicker">KonsultasiDokterAI • Doctor Visit Brief</p>
      <h1 class="doc-title">${safeTitle}</h1>
    </div>
    <div class="meta-box">
      <div>Prepared: ${generatedDate}</div>
      <span class="privacy-pill">Stored on this device • identifiers masked</span>
    </div>
  </header>

  <main>
    ${bodyHtml}

    <div class="notes-box">
      <div class="notes-label">Physician Notes &amp; Next Steps (During Appointment)</div>
    </div>
  </main>

  <footer class="disclaimer-footer">
    <strong>Mandatory Medical Disclaimer:</strong> ${safeDisclaimer}
  </footer>
`;

  // The brief is rendered into the main document and shown only by the print stylesheet.
  // Printing a hidden iframe does not work inside the desktop webview.
  document.getElementById(PRINT_ROOT_ID)?.remove();
  document.getElementById(PRINT_STYLE_ID)?.remove();

  const styleEl = document.createElement('style');
  styleEl.id = PRINT_STYLE_ID;
  styleEl.textContent = printCss;
  document.head.appendChild(styleEl);

  const root = document.createElement('div');
  root.id = PRINT_ROOT_ID;
  root.setAttribute('aria-hidden', 'true');
  root.innerHTML = printBodyHtml;
  document.body.appendChild(root);

  const previousTitle = document.title;
  document.title = `${title || 'Doctor Visit Brief'} — Doctor Visit Brief`;

  const cleanup = () => {
    window.removeEventListener('afterprint', cleanup);
    document.title = previousTitle;
    root.remove();
    styleEl.remove();
  };
  window.addEventListener('afterprint', cleanup);

  // Let the browser lay the brief out before the dialog captures the page.
  await new Promise<void>((resolve) => requestAnimationFrame(() => setTimeout(resolve, 60)));

  try {
    await printWindow();
  } catch (err) {
    cleanup();
    throw err;
  }
  // The native dialog does not always fire `afterprint`; the next print call also clears leftovers.
  setTimeout(cleanup, 120_000);
}
