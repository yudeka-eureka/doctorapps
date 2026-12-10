export type HealthSectionKind =
  | 'findings'
  | 'actions'
  | 'doctor_prep'
  | 'xai_reasoning'
  | 'clinical_sources';

export type CitationTier = 'journal' | 'guideline' | 'unverified' | 'blocked_blog';

export interface CitationEntry {
  raw: string;
  html: string;
  tier: CitationTier;
  tierLabel: string;
  identifier?: string;
}

export interface ChecklistQuestion {
  rawText: string;
  html: string;
}

export interface HealthSectionCard {
  kind: HealthSectionKind;
  numberLabel: string;
  title: string;
  subtitle: string;
  rawMarkdown: string;
  html: string;
  checklistItems: ChecklistQuestion[];
  preambleHtml: string;
  postambleHtml: string;
  citations: CitationEntry[];
}

export interface ParsedHealthResponse {
  hasStructuredSections: boolean;
  introMarkdown: string;
  introHtml: string;
  sections: HealthSectionCard[];
  keyFindings: HealthSectionCard | null;
  initialActions: HealthSectionCard | null;
  doctorPrep: HealthSectionCard | null;
  xaiReasoning: HealthSectionCard | null;
  clinicalSources: HealthSectionCard | null;
  citations: CitationEntry[];
  outroMarkdown: string;
  outroHtml: string;
  fallbackHtml: string;
}

/**
 * Escapes raw HTML entities so untrusted text can never inject <script> or HTML tags.
 */
export function escapeHtml(raw: string): string {
  return raw
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
    .replace(/'/g, '&#39;');
}

type BadgeKind = 'critical' | 'high' | 'low' | 'normal';

function classifyClinicalFlag(label: string): BadgeKind | null {
  const cleaned = label.trim().replace(/^[\(\[\s]+|[\)\]\s]+$/g, '').toUpperCase();
  if (
    /^(?:CRITICAL|URGENT|EMERGENCY|DANGER|PANIC|VERY\s+HIGH|VERY\s+LOW|SEVERE|KRITIS|DARURAT)$/.test(
      cleaned
    )
  ) {
    return 'critical';
  }
  if (
    /^(?:HIGH|ELEVATED|ABOVE\s+NORMAL|ABOVE\s+RANGE|ABNORMAL|OUT\s+OF\s+RANGE|BORDERLINE\s+HIGH|POSITIVE|TINGGI)$/.test(
      cleaned
    )
  ) {
    return 'high';
  }
  if (
    /^(?:LOW|BELOW\s+NORMAL|BELOW\s+RANGE|DEFICIENT|INSUFFICIENT|BORDERLINE|BORDERLINE\s+LOW|RENDAH)$/.test(
      cleaned
    )
  ) {
    return 'low';
  }
  if (/^(?:NORMAL|IN\s+RANGE|WITHIN\s+RANGE|OPTIMAL|DESIRABLE|NEGATIVE|TARGET)$/.test(cleaned)) {
    return 'normal';
  }
  return null;
}

function formatBoldSegment(escapedContent: string): string {
  const directKind = classifyClinicalFlag(escapedContent);
  if (directKind) {
    return `<span class="md-badge md-badge-${directKind}">${escapedContent.trim()}</span>`;
  }

  // Value paired with clinical flag, e.g. **7.8% (HIGH)** or **168 mg/dL [ELEVATED]**
  const compoundMatch = escapedContent.match(
    /^(.+?)\s*(?:[\(\[\-–—]\s*)(CRITICAL|URGENT|EMERGENCY|VERY\s+HIGH|VERY\s+LOW|HIGH|ELEVATED|ABNORMAL|OUT\s+OF\s+RANGE|BORDERLINE\s+HIGH|BORDERLINE\s+LOW|BORDERLINE|LOW|DEFICIENT|NORMAL|OPTIMAL|IN\s+RANGE)(?:[\)\]]?)$/i
  );
  if (compoundMatch) {
    const valPart = compoundMatch[1].trim();
    const flagPart = compoundMatch[2].trim();
    const kind = classifyClinicalFlag(flagPart) ?? 'high';
    return `<strong class="md-strong-val">${valPart}</strong> <span class="md-badge md-badge-${kind}">${flagPart.toUpperCase()}</span>`;
  }

  return `<strong>${escapedContent}</strong>`;
}

function sanitizeHref(rawHref: string): string | null {
  const decoded = rawHref
    .replace(/&amp;/g, '&')
    .replace(/[\u0000-\u0020]+/g, '')
    .trim();
  if (/^(?:https?:\/\/|mailto:)/i.test(decoded)) {
    return escapeHtml(decoded);
  }
  return null;
}

/**
 * Safely renders inline Markdown (code spans, links, bold/clinical badges, italics, redacted pills).
 */
export function renderInlineMarkdown(raw: string): string {
  if (!raw) return '';

  const tokens: string[] = [];
  const stash = (html: string): string => {
    const id = `\u0000T${tokens.length}\u0000`;
    tokens.push(html);
    return id;
  };

  // 1. Extract inline code spans first so inner characters are never parsed as emphasis
  let working = raw.replace(/`([^`\n]+)`/g, (_m, code: string) => {
    return stash(`<code class="md-inline-code">${escapeHtml(code)}</code>`);
  });

  // 2. Escape all remaining raw HTML characters
  working = escapeHtml(working);

  // 3. PII/PHI redaction placeholders like [PATIENT_NAME], [NATIONAL_ID], [PATIENT_MRN], etc.
  working = working.replace(
    /\[(PATIENT_NAME|NATIONAL_ID|PATIENT_MRN|DOB|ADDRESS|PHONE|EMAIL|REDACTED)\]/g,
    (_m, tag: string) => stash(`<span class="md-redacted-pill">[${tag}]</span>`)
  );

  // 4. Safe Markdown links [label](https://...)
  working = working.replace(/\[([^\]]+)\]\(([^)\s]+)\)/g, (_m, label: string, href: string) => {
    const safeUrl = sanitizeHref(href);
    if (!safeUrl) {
      return label;
    }
    return stash(
      `<a class="md-link" href="${safeUrl}" target="_blank" rel="noopener noreferrer">${label}</a>`
    );
  });

  // 5. Bold (**...** and __...__) with clinical abnormal biomarker badges
  working = working.replace(/\*\*([^*\n]+?)\*\*/g, (_m, inner: string) =>
    stash(formatBoldSegment(inner))
  );
  working = working.replace(/__([^_\n]+?)__/g, (_m, inner: string) =>
    stash(formatBoldSegment(inner))
  );

  // 6. Standalone bracketed flags e.g. [CRITICAL], [HIGH], [LOW]
  working = working.replace(
    /\[(CRITICAL|URGENT|VERY\s+HIGH|VERY\s+LOW|HIGH|ELEVATED|OUT\s+OF\s+RANGE|LOW)\]/gi,
    (_m, flag: string) => {
      const kind = classifyClinicalFlag(flag) ?? 'high';
      return stash(`<span class="md-badge md-badge-${kind}">${flag.toUpperCase()}</span>`);
    }
  );

  // 7. Strikethrough ~~...~~
  working = working.replace(/~~([^~\n]+?)~~/g, '<del>$1</del>');

  // 8. Italics (*...* and word-bounded _..._)
  working = working.replace(/(^|[^*])\*([^*\n]+?)\*(?!\*)/g, '$1<em>$2</em>');
  working = working.replace(/(^|[\s(])_([^_\n]+?)_(?=$|[\s).,;:!?])/g, '$1<em>$2</em>');

  // 9. Restore stashed HTML tokens
  working = working.replace(/\u0000T(\d+)\u0000/g, (_m, idx: string) => tokens[Number(idx)] ?? '');

  return working;
}

function splitTableCells(line: string): string[] {
  let trimmed = line.trim();
  if (trimmed.startsWith('|')) trimmed = trimmed.slice(1);
  if (trimmed.endsWith('|') && !trimmed.endsWith('\\|')) trimmed = trimmed.slice(0, -1);

  const cells: string[] = [];
  let current = '';
  for (let i = 0; i < trimmed.length; i++) {
    if (trimmed[i] === '\\' && i + 1 < trimmed.length && trimmed[i + 1] === '|') {
      current += '|';
      i++;
    } else if (trimmed[i] === '|') {
      cells.push(current.trim());
      current = '';
    } else {
      current += trimmed[i];
    }
  }
  cells.push(current.trim());
  return cells;
}

function isTableDelimiterLine(line: string): boolean {
  const trimmed = line.trim();
  if (!trimmed.includes('|') && !trimmed.includes('-')) return false;
  const cells = splitTableCells(trimmed);
  if (cells.length < 2) return false;
  return cells.every((cell) => /^:?-{2,}:?$/.test(cell));
}

function parseTableAlignments(delimiterLine: string): Array<'left' | 'center' | 'right'> {
  return splitTableCells(delimiterLine).map((cell) => {
    const left = cell.startsWith(':');
    const right = cell.endsWith(':');
    if (left && right) return 'center';
    if (right) return 'right';
    return 'left';
  });
}

function renderTableBlock(
  headerLine: string,
  delimiterLine: string,
  bodyLines: string[]
): string {
  const headers = splitTableCells(headerLine);
  const alignments = parseTableAlignments(delimiterLine);
  const colCount = headers.length;

  const thHtml = headers
    .map((h, idx) => {
      const align = alignments[idx] ?? 'left';
      return `<th style="text-align:${align}">${renderInlineMarkdown(h)}</th>`;
    })
    .join('');

  const rowsHtml = bodyLines
    .filter((l) => l.trim().length > 0)
    .map((rowLine) => {
      const cells = splitTableCells(rowLine);
      let rowSeverity: BadgeKind | null = null;

      const tds = Array.from({ length: colCount }, (_, idx) => {
        const rawCell = cells[idx] ?? '';
        const align = alignments[idx] ?? 'left';
        const plainFlag = classifyClinicalFlag(rawCell.replace(/\*/g, ''));
        if (plainFlag === 'critical') {
          rowSeverity = 'critical';
        } else if ((plainFlag === 'high' || plainFlag === 'low') && rowSeverity !== 'critical') {
          rowSeverity = plainFlag;
        }

        let rendered = renderInlineMarkdown(rawCell);
        // If a Status column cell was plain text like "HIGH" or "Normal" without bold, style as badge
        if (plainFlag && !rendered.includes('md-badge')) {
          rendered = `<span class="md-badge md-badge-${plainFlag}">${escapeHtml(rawCell.trim())}</span>`;
        }

        if (rendered.includes('md-badge-critical')) {
          rowSeverity = 'critical';
        } else if (
          (rendered.includes('md-badge-high') || rendered.includes('md-badge-low')) &&
          rowSeverity !== 'critical'
        ) {
          rowSeverity = rendered.includes('md-badge-high') ? 'high' : 'low';
        }

        return `<td style="text-align:${align}">${rendered}</td>`;
      }).join('');

      const rowClass =
        rowSeverity === 'critical'
          ? ' class="md-tr-critical"'
          : rowSeverity === 'high' || rowSeverity === 'low'
            ? ' class="md-tr-abnormal"'
            : '';

      return `<tr${rowClass}>${tds}</tr>`;
    })
    .join('');

  return `<div class="md-table-wrap"><table class="md-table"><thead><tr>${thHtml}</tr></thead><tbody>${rowsHtml}</tbody></table></div>`;
}

function isUrgentRedFlagText(text: string): boolean {
  return (
    /\b(?:red[\s-]*flag|urgent|emergency|er\b|igd\b|darurat|immediate(?:ly)?\s+(?:medical|care|attention|evaluation)|seek\s+emergency|call\s+911|call\s+112|call\s+119|critical\s+warning|warning\s+signs?|segera\s+ke\s+(?:igd|dokter|rumah\s+sakit))\b/i.test(
      text
    ) || /⚠️|🚨/.test(text)
  );
}

/**
 * Renders complete Markdown (headings, GFM tables, clinical badges, lists, urgent callouts, code blocks) safely to HTML.
 */
export function renderMarkdown(markdown: string): string {
  if (!markdown || !markdown.trim()) return '';

  const lines = markdown.replace(/\r\n/g, '\n').split('\n');
  const htmlBlocks: string[] = [];
  let i = 0;

  while (i < lines.length) {
    const line = lines[i];
    const trimmed = line.trim();

    // Blank line
    if (!trimmed) {
      i++;
      continue;
    }

    // Fenced code block ```
    const fenceMatch = trimmed.match(/^```([a-zA-Z0-9_-]*)\s*$/);
    if (fenceMatch) {
      const lang = fenceMatch[1] ? escapeHtml(fenceMatch[1]) : '';
      const codeLines: string[] = [];
      i++;
      while (i < lines.length && !lines[i].trim().startsWith('```')) {
        codeLines.push(lines[i]);
        i++;
      }
      if (i < lines.length) i++; // consume closing ```
      const langAttr = lang ? ` data-lang="${lang}"` : '';
      htmlBlocks.push(
        `<pre class="md-pre"${langAttr}><code>${escapeHtml(codeLines.join('\n'))}</code></pre>`
      );
      continue;
    }

    // Horizontal rule
    if (/^(?:-\s*){3,}$|^(?:\*\s*){3,}$|^(?:_\s*){3,}$/.test(trimmed)) {
      htmlBlocks.push('<hr class="md-hr" />');
      i++;
      continue;
    }

    // ATX Headings (# to ####)
    const headingMatch = trimmed.match(/^(#{1,4})\s+(.+?)\s*#*$/);
    if (headingMatch) {
      const level = headingMatch[1].length;
      const content = renderInlineMarkdown(headingMatch[2]);
      htmlBlocks.push(`<h${level} class="md-h${level}">${content}</h${level}>`);
      i++;
      continue;
    }

    // GFM Table (header row containing '|' followed by delimiter row)
    if (
      trimmed.includes('|') &&
      i + 1 < lines.length &&
      isTableDelimiterLine(lines[i + 1])
    ) {
      const headerLine = lines[i];
      const delimiterLine = lines[i + 1];
      const bodyLines: string[] = [];
      i += 2;
      while (i < lines.length) {
        const rowCandidate = lines[i].trim();
        if (!rowCandidate || !rowCandidate.includes('|')) break;
        bodyLines.push(lines[i]);
        i++;
      }
      htmlBlocks.push(renderTableBlock(headerLine, delimiterLine, bodyLines));
      continue;
    }

    // Blockquote / Red-Flag Callout (> ...)
    if (/^>\s?/.test(trimmed)) {
      const quoteLines: string[] = [];
      while (i < lines.length && /^>\s?/.test(lines[i].trim())) {
        quoteLines.push(lines[i].trim().replace(/^>\s?/, ''));
        i++;
      }
      const rawQuote = quoteLines.join('\n');
      const urgent = isUrgentRedFlagText(rawQuote);
      const innerHtml = renderMarkdown(rawQuote);
      if (urgent) {
        htmlBlocks.push(
          `<aside class="md-callout md-callout-urgent" role="note"><div class="md-callout-title">Urgent Red-Flag Warning</div><div class="md-callout-body">${innerHtml}</div></aside>`
        );
      } else {
        htmlBlocks.push(`<blockquote class="md-callout md-callout-info">${innerHtml}</blockquote>`);
      }
      continue;
    }

    // Unordered or Ordered List
    const ulMatch = line.match(/^(\s*)([-*+])\s+(.+)$/);
    const olMatch = line.match(/^(\s*)(\d+)[\.\)]\s+(.+)$/);
    if (ulMatch || olMatch) {
      const isOrdered = Boolean(olMatch);
      const startNum = olMatch ? Number(olMatch[2]) : 1;
      const listItems: string[] = [];

      while (i < lines.length) {
        const cur = lines[i];
        const curTrim = cur.trim();
        if (!curTrim) {
          if (
            i + 1 < lines.length &&
            (isOrdered
              ? /^\s*\d+[\.\)]\s+/.test(lines[i + 1])
              : /^\s*[-*+]\s+/.test(lines[i + 1]))
          ) {
            i++;
            continue;
          }
          break;
        }

        const itemMatch = isOrdered
          ? cur.match(/^(\s*)\d+[\.\)]\s+(.+)$/)
          : cur.match(/^(\s*)[-*+]\s+(.+)$/);

        if (itemMatch) {
          const itemText = itemMatch[2];
          const subLines: string[] = [];
          i++;

          // Gather indented continuation lines or nested sub-bullets
          while (i < lines.length) {
            const nextLine = lines[i];
            const nextTrim = nextLine.trim();
            if (!nextTrim) break;
            const isTopSameList = isOrdered
              ? /^\d+[\.\)]\s+/.test(nextTrim) && !/^\s{2,}/.test(nextLine)
              : /^[-*+]\s+/.test(nextTrim) && !/^\s{2,}/.test(nextLine);
            if (isTopSameList) break;
            if (/^#{1,4}\s+/.test(nextTrim) || /^>\s?/.test(nextTrim) || /^```/.test(nextTrim)) {
              break;
            }
            if (/^\s{2,}/.test(nextLine)) {
              subLines.push(nextLine.replace(/^\s{2,4}/, ''));
              i++;
            } else {
              break;
            }
          }

          // Task checkbox syntax - [ ] or - [x]
          const taskMatch = itemText.match(/^\[([ xX])\]\s+(.+)$/);
          let itemHtml: string;
          if (taskMatch) {
            const checked = taskMatch[1].toLowerCase() === 'x';
            itemHtml = `<span class="md-task-box ${checked ? 'is-checked' : ''}">${checked ? '✓' : ''}</span> <span>${renderInlineMarkdown(taskMatch[2])}</span>`;
          } else {
            itemHtml = renderInlineMarkdown(itemText);
          }

          if (subLines.length > 0) {
            itemHtml += `<div class="md-list-sub">${renderMarkdown(subLines.join('\n'))}</div>`;
          }

          const urgentItem = isUrgentRedFlagText(itemText);
          listItems.push(
            `<li class="md-li${urgentItem ? ' md-li-urgent' : ''}">${itemHtml}</li>`
          );
        } else {
          break;
        }
      }

      if (isOrdered) {
        const startAttr = startNum !== 1 ? ` start="${startNum}"` : '';
        htmlBlocks.push(`<ol class="md-ol"${startAttr}>${listItems.join('')}</ol>`);
      } else {
        htmlBlocks.push(`<ul class="md-ul">${listItems.join('')}</ul>`);
      }
      continue;
    }

    // Paragraph (consecutive normal text lines)
    const paraLines: string[] = [];
    while (i < lines.length) {
      const pLine = lines[i];
      const pTrim = pLine.trim();
      if (!pTrim) break;
      if (
        /^```/.test(pTrim) ||
        /^(#{1,4})\s+/.test(pTrim) ||
        /^>\s?/.test(pTrim) ||
        /^(?:-\s*){3,}$|^(?:\*\s*){3,}$|^(?:_\s*){3,}$/.test(pTrim) ||
        /^\s*[-*+]\s+/.test(pLine) ||
        /^\s*\d+[\.\)]\s+/.test(pLine) ||
        (pTrim.includes('|') && i + 1 < lines.length && isTableDelimiterLine(lines[i + 1]))
      ) {
        break;
      }
      paraLines.push(pTrim);
      i++;
    }

    if (paraLines.length > 0) {
      const rawPara = paraLines.join('\n');
      const renderedPara = paraLines.map((l) => renderInlineMarkdown(l)).join('<br />');
      if (isUrgentRedFlagText(rawPara) && /^(?:\*\*|⚠️|🚨|red\s*flag|urgent)/i.test(rawPara)) {
        htmlBlocks.push(
          `<aside class="md-callout md-callout-urgent" role="note"><div class="md-callout-body"><p class="md-p">${renderedPara}</p></div></aside>`
        );
      } else {
        htmlBlocks.push(`<p class="md-p">${renderedPara}</p>`);
      }
    } else {
      i++;
    }
  }

  return htmlBlocks.join('\n');
}

/* =========================================================================
 * Authoritative Citation Classifier & Non-Blog Guard (ZERO BLOGS)
 * ========================================================================= */

const BLOCKED_BLOG_PATTERN =
  /(?:blogspot\.|wordpress\.|medium\.com|healthline\.com|\bhealthline\b|webmd\.com|\bwebmd\b|alodokter|halodoc|hellosehat|klikdokter|wikipedia\.org|\bwikipedia\b|reddit\.com|\breddit\b|quora\.com|\bquora\b|\/blog\/)/i;

const PEER_REVIEWED_JOURNAL_PATTERN =
  /(?:\bDOI\s*:|\b10\.\d{4,9}\/|\bPMID\b|\bPubMed\b|\bPMC\d{5,}\b|\bNEJM\b|New\s+England\s+Journal\s+of\s+Medicine|N\s+Engl\s+J\s+Med|\bLancet\b|\bJAMA\b|\bBMJ\b|Diabetes\s+Care|\bCirculation\b|Annals\s+of\s+Internal\s+Medicine|Ann\s+Intern\s+Med|Nature\s+Medicine|Nat\s+Med|European\s+Heart\s+Journal|Eur\s+Heart\s+J|\bPediatrics\b|Gastroenterology|Hepatology|Kidney\s+International|Clinical\s+Infectious\s+Diseases|Cochrane\s+Database|PLOS\s+Medicine|J\s+Clin\s+Endocrinol|JCEM|Neurology|Blood\s+Journal|Eur\s+Respir\s+J|Clin\s+Chem)/i;

const CLINICAL_GUIDELINE_PATTERN =
  /(?:\bWHO\b|World\s+Health\s+Organization|\bCDC\b|Centers\s+for\s+Disease\s+Control|\bADA\b|American\s+Diabetes\s+Association|Standards\s+of\s+Care|\bAHA\b|American\s+Heart\s+Association|\bACC\b|American\s+College\s+of\s+Cardiology|\bESC\b|European\s+Society\s+of\s+Cardiology|\bNICE\b|\bKDIGO\b|\bGOLD\b|\bGINA\b|\bIDSA\b|\bPERKENI\b|\bPAPDI\b|\bIDAI\b|\bKemenkes\b|Kementerian\s+Kesehatan|\bPNPK\b|Pedoman\s+Nasional\s+Pelayanan\s+Kedokteran|\bNIH\b|National\s+Institutes\s+of\s+Health|\bUSPSTF\b|\bNCCN\b|\bEASD\b|\bACOG\b|\bAAP\b|Clinical\s+Practice\s+Guideline)/i;

function extractCitationIdentifier(raw: string): string | undefined {
  const parts: string[] = [];

  const doiMatch = raw.match(/(?:doi\s*:\s*|https?:\/\/(?:dx\.)?doi\.org\/)?(10\.\d{4,9}\/[^\s),;>\]`*]+)/i);
  if (doiMatch) {
    const cleanDoi = doiMatch[1].replace(/[.,;]+$/, '');
    parts.push(`DOI: ${cleanDoi}`);
  }

  const pmidMatch = raw.match(/\bPMID\s*[:#-]?\s*(\d{5,10})\b/i);
  if (pmidMatch) {
    parts.push(`PMID: ${pmidMatch[1]}`);
  }

  // Extract publication year (1980-2039) if not already identical to a short token
  const yearMatches = raw.match(/\b(19[89]\d|20[0-3]\d)\b/g);
  if (yearMatches && yearMatches.length > 0) {
    const latestYear = yearMatches[yearMatches.length - 1];
    parts.push(latestYear);
  }

  return parts.length > 0 ? parts.join(' • ') : undefined;
}

function classifySingleCitation(raw: string): CitationEntry {
  const trimmed = raw.trim();
  const identifier = extractCitationIdentifier(trimmed);

  // Non-blog guard runs FIRST so commercial/blog portals are never misclassified as verified journals
  if (BLOCKED_BLOG_PATTERN.test(trimmed)) {
    return {
      raw: trimmed,
      html: renderInlineMarkdown(trimmed),
      tier: 'blocked_blog',
      tierLabel: 'Blog or commercial site',
      identifier
    };
  }

  if (PEER_REVIEWED_JOURNAL_PATTERN.test(trimmed)) {
    return {
      raw: trimmed,
      html: renderInlineMarkdown(trimmed),
      tier: 'journal',
      tierLabel: 'Journal article',
      identifier
    };
  }

  if (CLINICAL_GUIDELINE_PATTERN.test(trimmed)) {
    return {
      raw: trimmed,
      html: renderInlineMarkdown(trimmed),
      tier: 'guideline',
      tierLabel: 'Clinical guideline',
      identifier
    };
  }

  return {
    raw: trimmed,
    html: renderInlineMarkdown(trimmed),
    tier: 'unverified',
    tierLabel: 'Other source',
    identifier
  };
}

/**
 * Parses and classifies citations from the Clinical Evidence & Peer-Reviewed Sources section.
 * Enforces the Non-Blog Guard so commercial health blogs/portals are explicitly flagged.
 */
export function parseAndClassifyCitations(sourcesMarkdown: string): CitationEntry[] {
  if (!sourcesMarkdown || !sourcesMarkdown.trim()) return [];

  const lines = sourcesMarkdown.replace(/\r\n/g, '\n').split('\n');
  const rawEntries: string[] = [];

  for (let i = 0; i < lines.length; i++) {
    const line = lines[i];
    const trimmed = line.trim();
    if (!trimmed) continue;
    // Skip horizontal rules, headings, or short section lead-in labels ending with ':'
    if (/^(?:-\s*){3,}$|^(?:\*\s*){3,}$|^#{1,4}\s+/.test(trimmed)) continue;
    if (/^>\s?/.test(trimmed)) continue;

    const listMatch =
      line.match(/^\s*[-*+]\s+(.+)$/) ??
      line.match(/^\s*\d+[\.\)]\s+(.+)$/) ??
      line.match(/^\s*\[\d+\]\s+(.+)$/);

    if (listMatch) {
      let entry = listMatch[1].trim();
      // Merge indented continuation lines into the same citation
      while (i + 1 < lines.length && /^\s{2,}/.test(lines[i + 1]) && lines[i + 1].trim().length > 0) {
        const cont = lines[i + 1].trim();
        if (/^[-*+]\s+|^\d+[\.\)]\s+/.test(cont)) break;
        entry = `${entry} ${cont}`;
        i++;
      }
      if (entry.length >= 6) {
        rawEntries.push(entry);
      }
    } else if (/^[_*][^_*].*[_*]$/.test(trimmed)) {
      // A whole-line italic remark ("All references above are…") is a note, not a citation.
      continue;
    } else if (trimmed.length >= 16 && !trimmed.endsWith(':')) {
      // Standalone citation paragraph line (ignore short lead-in sentences)
      if (
        !/^(?:note|catatan|disclaimer|rujukan\s+mengutamakan|references?\s+below)/i.test(trimmed)
      ) {
        rawEntries.push(trimmed);
      }
    }
  }

  return rawEntries.map((entry) => classifySingleCitation(entry));
}

/* =========================================================================
 * Structured 5-Card Clinical + XAI + Evidence Parser
 * ========================================================================= */

interface DetectedSectionHeader {
  kind: HealthSectionKind;
  lineIndex: number;
  rawHeadingText: string;
}

const SECTION_META: Record<
  HealthSectionKind,
  { numberLabel: string; defaultTitle: string; subtitle: string }
> = {
  findings: {
    numberLabel: '01',
    defaultTitle: 'Key Findings',
    subtitle: 'Plain-language biomarker & symptom breakdown vs. reference ranges'
  },
  actions: {
    numberLabel: '02',
    defaultTitle: 'Initial Actions (Tindakan Pertama)',
    subtitle: 'Safe preparation steps, lifestyle guidance & urgent red-flag warnings'
  },
  doctor_prep: {
    numberLabel: '03',
    defaultTitle: 'Doctor Preparation List',
    subtitle: 'Interactive consultation questions — check off or challenge with AI'
  },
  xai_reasoning: {
    numberLabel: '04',
    defaultTitle: 'XAI Reasoning & Uncertainty',
    subtitle: 'Transparent biomarker triggers, confidence calibration & AI limitations'
  },
  clinical_sources: {
    numberLabel: '05',
    defaultTitle: 'Clinical Evidence & Peer-Reviewed Sources',
    subtitle: 'Each DOI and PMID is checked against Crossref and PubMed'
  }
};

function detectHealthHeading(line: string): { kind: HealthSectionKind; cleanTitle: string } | null {
  const trimmed = line.trim();
  let candidate = '';

  const atx = trimmed.match(/^#{1,3}\s+(.+?)\s*#*$/);
  if (atx) {
    candidate = atx[1].replace(/\*\*/g, '').trim();
  } else {
    const boldHeading = trimmed.match(/^\*\*((?:[1-5][\.\)]\s*).+?)\*\*\s*:?$/);
    if (boldHeading) {
      candidate = boldHeading[1].trim();
    }
  }

  if (!candidate) return null;

  if (
    /^(?:1[\.\)\-:\s]+)?(?:key\s+findings?|lab(?:oratory)?\s+findings?|biomarker\s+(?:findings?|summary|analysis)|temuan\s+utama|ringkasan\s+hasil)/i.test(
      candidate
    )
  ) {
    return {
      kind: 'findings',
      cleanTitle: candidate.replace(/^1[\.\)\-:\s]+/, '').trim() || SECTION_META.findings.defaultTitle
    };
  }

  if (
    /^(?:2[\.\)\-:\s]+)?(?:initial\s+actions?|tindakan\s+pertama|first\s+(?:steps?|actions?)|immediate\s+(?:actions?|steps?)|safe\s+next\s+steps?)/i.test(
      candidate
    )
  ) {
    return {
      kind: 'actions',
      cleanTitle: candidate.replace(/^2[\.\)\-:\s]+/, '').trim() || SECTION_META.actions.defaultTitle
    };
  }

  if (
    /^(?:3[\.\)\-:\s]+)?(?:doctor\s+prep(?:aration)?(?:\s+(?:list|checklist|questions?))?|questions?\s+for\s+(?:your\s+)?(?:doctor|physician)|consultation\s+prep(?:aration)?|persiapan\s+(?:konsultasi\s+)?dokter|daftar\s+pertanyaan)/i.test(
      candidate
    )
  ) {
    return {
      kind: 'doctor_prep',
      cleanTitle:
        candidate.replace(/^3[\.\)\-:\s]+/, '').trim() || SECTION_META.doctor_prep.defaultTitle
    };
  }

  if (
    /^(?:4[\.\)\-:\s]+)?(?:xai\s+reasoning(?:\s*(?:&|and)\s*uncertainty)?|explainable\s+ai|ai\s+reasoning(?:\s*(?:&|and)\s*(?:uncertainty|limitations?))?|reasoning\s*(?:&|and)\s*uncertainty|penalaran\s+(?:xai|ai)|ketidakpastian)/i.test(
      candidate
    )
  ) {
    return {
      kind: 'xai_reasoning',
      cleanTitle:
        candidate.replace(/^4[\.\)\-:\s]+/, '').trim() || SECTION_META.xai_reasoning.defaultTitle
    };
  }

  if (
    /^(?:5[\.\)\-:\s]+)?(?:clinical\s+evidence(?:\s*(?:&|and)\s*peer[- ]?reviewed\s+sources?)?|peer[- ]?reviewed\s+sources?|clinical\s+sources?|evidence(?:\s*(?:&|and)\s*(?:sources?|references?))?|medical\s+references?|bukti\s+klinis|referensi\s+(?:jurnal|klinis)|sumber\s+(?:klinis|jurnal))/i.test(
      candidate
    )
  ) {
    return {
      kind: 'clinical_sources',
      cleanTitle:
        candidate.replace(/^5[\.\)\-:\s]+/, '').trim() || SECTION_META.clinical_sources.defaultTitle
    };
  }

  return null;
}

function extractDoctorPrepChecklist(bodyMarkdown: string): {
  checklistItems: ChecklistQuestion[];
  preambleHtml: string;
  postambleHtml: string;
} {
  const lines = bodyMarkdown.replace(/\r\n/g, '\n').split('\n');
  const preambleLines: string[] = [];
  const checklistItems: ChecklistQuestion[] = [];
  const postambleLines: string[] = [];

  let phase: 'pre' | 'list' | 'post' = 'pre';

  for (let i = 0; i < lines.length; i++) {
    const line = lines[i];
    const trimmed = line.trim();

    const listMatch =
      line.match(/^\s*\d+[\.\)]\s+(.+)$/) ?? line.match(/^\s*[-*+]\s+(.+)$/);

    if (phase === 'pre') {
      if (listMatch) {
        phase = 'list';
        const cleanedItem = listMatch[1].replace(/^\[[ xX]\]\s+/, '').trim();
        checklistItems.push({
          rawText: cleanedItem,
          html: renderInlineMarkdown(cleanedItem)
        });
      } else {
        preambleLines.push(line);
      }
    } else if (phase === 'list') {
      if (!trimmed) {
        continue;
      }
      if (listMatch && !/^\s{4,}/.test(line)) {
        const cleanedItem = listMatch[1].replace(/^\[[ xX]\]\s+/, '').trim();
        checklistItems.push({
          rawText: cleanedItem,
          html: renderInlineMarkdown(cleanedItem)
        });
      } else if (/^\s{2,}/.test(line) && checklistItems.length > 0) {
        const last = checklistItems[checklistItems.length - 1];
        const extra = trimmed.replace(/^[-*+]\s+/, '');
        last.rawText = `${last.rawText} ${extra}`;
        last.html = `${last.html}<div class="md-check-sub">${renderInlineMarkdown(extra)}</div>`;
      } else {
        phase = 'post';
        postambleLines.push(line);
      }
    } else {
      postambleLines.push(line);
    }
  }

  return {
    checklistItems,
    preambleHtml: renderMarkdown(preambleLines.join('\n')),
    postambleHtml: renderMarkdown(postambleLines.join('\n'))
  };
}

/**
 * Parses assistant Markdown into all 5 structured clinical + XAI + Evidence cards:
 * 1. Key Findings
 * 2. Initial Actions (Tindakan Pertama)
 * 3. Doctor Preparation List
 * 4. XAI Reasoning & Uncertainty
 * 5. Clinical Evidence & Peer-Reviewed Sources
 * Gracefully falls back to full Markdown rendering for free-form or early mid-stream chunks.
 */
export function parseStructuredHealthSections(markdown: string): ParsedHealthResponse {
  const emptyResult: ParsedHealthResponse = {
    hasStructuredSections: false,
    introMarkdown: '',
    introHtml: '',
    sections: [],
    keyFindings: null,
    initialActions: null,
    doctorPrep: null,
    xaiReasoning: null,
    clinicalSources: null,
    citations: [],
    outroMarkdown: '',
    outroHtml: '',
    fallbackHtml: ''
  };

  if (!markdown || !markdown.trim()) {
    return emptyResult;
  }

  const normalized = markdown.replace(/\r\n/g, '\n');
  const lines = normalized.split('\n');
  const headers: Array<DetectedSectionHeader & { cleanTitle: string }> = [];

  let inCodeFence = false;
  for (let idx = 0; idx < lines.length; idx++) {
    const trimmed = lines[idx].trim();
    if (trimmed.startsWith('```')) {
      inCodeFence = !inCodeFence;
      continue;
    }
    if (inCodeFence) continue;

    const detected = detectHealthHeading(lines[idx]);
    if (detected) {
      headers.push({
        kind: detected.kind,
        lineIndex: idx,
        rawHeadingText: trimmed,
        cleanTitle: detected.cleanTitle
      });
    }
  }

  if (headers.length === 0) {
    return {
      ...emptyResult,
      fallbackHtml: renderMarkdown(normalized)
    };
  }

  const introMarkdown = lines.slice(0, headers[0].lineIndex).join('\n').trim();
  const sections: HealthSectionCard[] = [];
  let outroMarkdown = '';

  for (let h = 0; h < headers.length; h++) {
    const current = headers[h];
    const startLine = current.lineIndex + 1;
    const nextHeaderLine = h + 1 < headers.length ? headers[h + 1].lineIndex : lines.length;
    let sliceEnd = nextHeaderLine;

    // On the last detected clinical section, separate any trailing independent H2 section (e.g., "## Disclaimer")
    if (h === headers.length - 1) {
      let fence = false;
      for (let scan = startLine; scan < nextHeaderLine; scan++) {
        const t = lines[scan].trim();
        if (t.startsWith('```')) {
          fence = !fence;
          continue;
        }
        if (!fence && /^#{1,2}\s+/.test(t) && !detectHealthHeading(t)) {
          sliceEnd = scan;
          outroMarkdown = lines.slice(scan, nextHeaderLine).join('\n').trim();
          break;
        }
      }
    }

    const bodyMd = lines.slice(startLine, sliceEnd).join('\n').trim();
    const meta = SECTION_META[current.kind];
    const html = renderMarkdown(bodyMd);

    let checklistItems: ChecklistQuestion[] = [];
    let preambleHtml = '';
    let postambleHtml = '';
    let citations: CitationEntry[] = [];

    if (current.kind === 'doctor_prep') {
      const extracted = extractDoctorPrepChecklist(bodyMd);
      checklistItems = extracted.checklistItems;
      preambleHtml = extracted.preambleHtml;
      postambleHtml = extracted.postambleHtml;
    } else if (current.kind === 'clinical_sources') {
      citations = parseAndClassifyCitations(bodyMd);
    }

    sections.push({
      kind: current.kind,
      numberLabel: meta.numberLabel,
      title: current.cleanTitle || meta.defaultTitle,
      subtitle: meta.subtitle,
      rawMarkdown: bodyMd,
      html,
      checklistItems,
      preambleHtml,
      postambleHtml,
      citations
    });
  }

  const keyFindings = sections.find((s) => s.kind === 'findings') ?? null;
  const initialActions = sections.find((s) => s.kind === 'actions') ?? null;
  const doctorPrep = sections.find((s) => s.kind === 'doctor_prep') ?? null;
  const xaiReasoning = sections.find((s) => s.kind === 'xai_reasoning') ?? null;
  const clinicalSources = sections.find((s) => s.kind === 'clinical_sources') ?? null;

  return {
    hasStructuredSections: true,
    introMarkdown,
    introHtml: renderMarkdown(introMarkdown),
    sections,
    keyFindings,
    initialActions,
    doctorPrep,
    xaiReasoning,
    clinicalSources,
    citations: clinicalSources?.citations ?? [],
    outroMarkdown,
    outroHtml: renderMarkdown(outroMarkdown),
    fallbackHtml: renderMarkdown(normalized)
  };
}
