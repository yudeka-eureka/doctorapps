<script lang="ts">
  import { untrack } from 'svelte';
  import type { DocumentAttachment, RedactionItem } from '../types';
  import { escapeHtml } from '../markdown';

  interface Props {
    open: boolean;
    documents: DocumentAttachment[];
    pendingMessage: string;
    onConfirmSend: (overrides: Record<string, string>, useScrubbed: boolean) => void;
    onClose: () => void;
  }

  let { open, documents, pendingMessage, onConfirmSend, onClose }: Props = $props();

  const CANONICAL_PII_PILLS = [
    { placeholder: '[PATIENT_NAME]', label: 'Patient Name' },
    { placeholder: '[NATIONAL_ID]', label: 'NIK / SSN' },
    { placeholder: '[PATIENT_MRN]', label: 'Hospital MRN' },
    { placeholder: '[DOB]', label: 'Date of Birth' },
    { placeholder: '[ADDRESS]', label: 'Address' },
    { placeholder: '[PHONE]', label: 'Phone' },
    { placeholder: '[EMAIL]', label: 'Email' }
  ] as const;

  let activeDocId = $state<string>('');
  let viewMode = $state<'split' | 'scrubbed' | 'raw'>('split');
  let useScrubbed = $state<boolean>(true);
  let editableOverrides = $state<Record<string, string>>({});
  let editorEl: HTMLTextAreaElement | undefined = $state(undefined);
  let wasOpen = false;

  $effect(() => {
    const docList = documents;
    if (open && !wasOpen) {
      const initial: Record<string, string> = {};
      for (const doc of docList) {
        initial[doc.id] = doc.scrubbedText;
      }
      editableOverrides = initial;
      activeDocId = docList[0]?.id ?? '';
      useScrubbed = true;
      viewMode = 'split';
      wasOpen = true;
    } else if (open && wasOpen) {
      untrack(() => {
        for (const doc of docList) {
          if (!(doc.id in editableOverrides)) {
            editableOverrides[doc.id] = doc.scrubbedText;
          }
        }
        if (!docList.some((d) => d.id === activeDocId)) {
          activeDocId = docList[0]?.id ?? '';
        }
      });
    } else if (!open && wasOpen) {
      wasOpen = false;
    }
  });

  let activeDoc = $derived<DocumentAttachment | null>(
    documents.find((d) => d.id === activeDocId) ?? documents[0] ?? null
  );

  function previewPromptScrub(raw: string): {
    scrubbed: string;
    counts: Record<string, number>;
  } {
    const counts: Record<string, number> = {};
    if (!raw) return { scrubbed: '', counts };

    let text = raw;
    const applyRule = (regex: RegExp, placeholder: string, prefixGroup = false) => {
      text = text.replace(regex, (...args) => {
        counts[placeholder] = (counts[placeholder] ?? 0) + 1;
        if (prefixGroup && typeof args[1] === 'string') {
          return `${args[1]}${placeholder}`;
        }
        return placeholder;
      });
    };

    applyRule(
      /((?:Patient\s*Name|Nama\s*Pasien|Pasien|Name|Nama)\s*[:#-]\s*)([^\n,;]+)/gi,
      '[PATIENT_NAME]',
      true
    );
    applyRule(/\b(?:\d{16}|\d{3}-\d{2}-\d{4})\b/g, '[NATIONAL_ID]');
    applyRule(
      /\b(?:MRN|No\.?\s*RM|Patient\s*ID|Med(?:ical)?\s*Rec(?:ord)?|Reg\.?\s*No)\s*[:#-]?\s*[A-Z0-9-]+/gi,
      '[PATIENT_MRN]'
    );
    applyRule(
      /((?:DOB|Date\s*of\s*Birth|Tgl\.?\s*Lahir|Tanggal\s*Lahir)\s*[:#-]\s*)([^\n,;]+)/gi,
      '[DOB]',
      true
    );
    applyRule(/((?:Address|Alamat)\s*[:#-]\s*)([^\n]+)/gi, '[ADDRESS]', true);
    applyRule(/[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}/g, '[EMAIL]');
    applyRule(/(?:\+62|62|0)8\d{7,11}\b|\+?\d[\d\s().-]{8,}\d/g, '[PHONE]');

    return { scrubbed: text, counts };
  }

  let promptPreview = $derived(previewPromptScrub(pendingMessage));

  function normalizePlaceholder(item: RedactionItem): string {
    const ph = item.placeholder.trim().toUpperCase();
    if (ph.startsWith('[') && ph.endsWith(']')) return ph;
    const cat = item.category.trim().toUpperCase();
    if (cat.includes('NAME') || cat.includes('NAMA')) return '[PATIENT_NAME]';
    if (cat.includes('NIK') || cat.includes('SSN') || cat.includes('NATIONAL')) return '[NATIONAL_ID]';
    if (cat.includes('MRN') || cat.includes('RM')) return '[PATIENT_MRN]';
    if (cat.includes('DOB') || cat.includes('BIRTH') || cat.includes('LAHIR')) return '[DOB]';
    if (cat.includes('ADDR') || cat.includes('ALAMAT')) return '[ADDRESS]';
    if (cat.includes('PHONE') || cat.includes('TEL')) return '[PHONE]';
    if (cat.includes('EMAIL') || cat.includes('MAIL')) return '[EMAIL]';
    return `[${ph || 'REDACTED'}]`;
  }

  let summaryPills = $derived.by(() => {
    const counts: Record<string, number> = {};
    for (const pill of CANONICAL_PII_PILLS) {
      counts[pill.placeholder] = 0;
    }

    for (const doc of documents) {
      for (const item of doc.redactions) {
        const key = normalizePlaceholder(item);
        counts[key] = (counts[key] ?? 0) + (item.count || 1);
      }
    }

    for (const [ph, c] of Object.entries(promptPreview.counts)) {
      counts[ph] = (counts[ph] ?? 0) + c;
    }

    return CANONICAL_PII_PILLS.map((pill) => ({
      placeholder: pill.placeholder,
      label: pill.label,
      count: counts[pill.placeholder] ?? 0
    }));
  });

  let totalRedactionCount = $derived(
    summaryPills.reduce((sum, pill) => sum + pill.count, 0)
  );

  function countDocRedactions(doc: DocumentAttachment): number {
    return doc.redactions.reduce((acc, r) => acc + (r.count || 1), 0);
  }

  function renderHighlightedRawText(doc: DocumentAttachment): string {
    const raw = doc.rawText || '';
    if (!raw) return '<span class="empty-raw-note">No text extracted.</span>';

    const originals = Array.from(
      new Set(
        doc.redactions
          .map((r) => r.original?.trim())
          .filter((s): s is string => Boolean(s && s.length >= 2))
      )
    ).sort((a, b) => b.length - a.length);

    if (originals.length === 0) {
      return escapeHtml(raw);
    }

    const escapedPattern = originals
      .map((str) => str.replace(/[.*+?^${}()|[\]\\]/g, '\\$&'))
      .join('|');
    const regex = new RegExp(`(${escapedPattern})`, 'g');

    const parts = raw.split(regex);
    const matchSet = new Set(originals);

    return parts
      .map((part) =>
        matchSet.has(part)
          ? `<mark class="pii-highlight-mark">${escapeHtml(part)}</mark>`
          : escapeHtml(part)
      )
      .join('');
  }

  function insertOrMaskToken(token: string): void {
    if (!activeDoc) return;
    const current = editableOverrides[activeDoc.id] ?? activeDoc.scrubbedText;
    if (!editorEl) {
      editableOverrides[activeDoc.id] = `${current} ${token}`;
      return;
    }

    const start = editorEl.selectionStart ?? current.length;
    const end = editorEl.selectionEnd ?? current.length;
    const updated = `${current.slice(0, start)}${token}${current.slice(end)}`;
    editableOverrides[activeDoc.id] = updated;

    queueMicrotask(() => {
      if (editorEl) {
        editorEl.focus();
        const cursor = start + token.length;
        editorEl.setSelectionRange(cursor, cursor);
      }
    });
  }

  function resetActiveDocToAutoScrubbed(): void {
    if (!activeDoc) return;
    editableOverrides[activeDoc.id] = activeDoc.scrubbedText;
  }

  function handleApprove(): void {
    const snapshot: Record<string, string> = {};
    for (const doc of documents) {
      snapshot[doc.id] = editableOverrides[doc.id] ?? doc.scrubbedText;
    }
    onConfirmSend(snapshot, useScrubbed);
  }

  function handleWindowKeydown(event: KeyboardEvent): void {
    if (open && event.key === 'Escape') {
      event.preventDefault();
      onClose();
    }
  }

  function handleBackdropClick(event: MouseEvent): void {
    if (event.target === event.currentTarget) {
      onClose();
    }
  }
</script>

<svelte:window onkeydown={handleWindowKeydown} />

{#if open}
  <!-- svelte-ignore a11y_click_events_have_key_events -->
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <div
    class="m3-dialog-scrim"
    onclick={handleBackdropClick}
    role="dialog"
    aria-modal="true"
    aria-labelledby="redaction-modal-title"
  >
    <div class="m3-dialog-surface">
      <header class="dialog-header">
        <div class="header-title-group">
          <div class="shield-badge" aria-hidden="true">
            <svg viewBox="0 0 20 20" fill="none" width="19" height="19">
              <path
                d="M10 2.25L16.5 4.85V9.65C16.5 13.75 13.72 17.15 10 18.1C6.28 17.15 3.5 13.75 3.5 9.65V4.85L10 2.25Z"
                stroke="currentColor"
                stroke-width="1.7"
              />
              <path
                d="M7.3 10.1L9.15 11.95L12.95 8.15"
                stroke="currentColor"
                stroke-width="1.8"
                stroke-linecap="round"
                stroke-linejoin="round"
              />
            </svg>
          </div>
          <div>
            <h2 id="redaction-modal-title" class="dialog-title">
              Human-in-the-Loop PII / PHI Redaction Review
            </h2>
            <p class="dialog-subtitle">
              Verify and edit locally scrubbed clinical text before anything leaves your device.
            </p>
          </div>
        </div>

        <div class="header-right">
          <span class="total-masked-chip" class:has-detections={totalRedactionCount > 0}>
            {totalRedactionCount}
            {totalRedactionCount === 1 ? 'identifier' : 'identifiers'} masked
          </span>
          <button
            type="button"
            class="close-icon-btn"
            onclick={onClose}
            aria-label="Close redaction preview"
          >
            ×
          </button>
        </div>
      </header>

      <section class="pii-filter-strip" aria-label="Detected PII categories">
        {#each summaryPills as pill (pill.placeholder)}
          <div class="m3-filter-chip" class:is-selected={pill.count > 0}>
            {#if pill.count > 0}
              <span class="filter-check" aria-hidden="true">✓</span>
            {/if}
            <code class="pii-chip-code">{pill.placeholder}</code>
            <span class="pii-chip-count">×{pill.count}</span>
          </div>
        {/each}
      </section>

      <div class="dialog-body">
        {#if documents.length > 0 && activeDoc}
          <div class="doc-toolbar">
            <div class="doc-tabs" role="tablist" aria-label="Attached documents">
              {#each documents as doc (doc.id)}
                {@const docCount = countDocRedactions(doc)}
                <button
                  type="button"
                  role="tab"
                  aria-selected={doc.id === activeDoc.id}
                  class="doc-tab-btn"
                  class:is-active={doc.id === activeDoc.id}
                  onclick={() => (activeDocId = doc.id)}
                >
                  <span class="tab-filename">{doc.filename}</span>
                  <span class="tab-count">{docCount} PII</span>
                </button>
              {/each}
            </div>

            <div class="m3-segmented-group" role="group" aria-label="Preview layout">
              <button
                type="button"
                class="seg-btn"
                class:is-selected={viewMode === 'split'}
                onclick={() => (viewMode = 'split')}
              >
                Side-by-Side
              </button>
              <button
                type="button"
                class="seg-btn"
                class:is-selected={viewMode === 'scrubbed'}
                onclick={() => (viewMode = 'scrubbed')}
              >
                Scrubbed (Editable)
              </button>
              <button
                type="button"
                class="seg-btn"
                class:is-selected={viewMode === 'raw'}
                onclick={() => (viewMode = 'raw')}
              >
                Raw Extracted
              </button>
            </div>
          </div>

          <div class="comparison-grid" class:single-col={viewMode !== 'split'}>
            {#if viewMode === 'split' || viewMode === 'raw'}
              <div class="preview-pane pane-raw">
                <div class="pane-header">
                  <span class="pane-title">Original Extracted Text (Stays Local)</span>
                  <span class="pane-tag tag-local">Encrypted on Disk</span>
                </div>
                <div class="raw-text-box">
                  {@html renderHighlightedRawText(activeDoc)}
                </div>
              </div>
            {/if}

            {#if viewMode === 'split' || viewMode === 'scrubbed'}
              <div class="preview-pane pane-scrubbed">
                <div class="pane-header">
                  <span class="pane-title">Scrubbed Payload (Editable Before Send)</span>
                  <div class="quick-mask-tools">
                    <button
                      type="button"
                      class="mini-tonal-btn"
                      onclick={() => insertOrMaskToken('[REDACTED]')}
                      title="Replace selected text in editor with [REDACTED]"
                    >
                      Mask Selection
                    </button>
                    <button
                      type="button"
                      class="mini-tonal-btn"
                      onclick={() => insertOrMaskToken('[PATIENT_NAME]')}
                    >
                      + [PATIENT_NAME]
                    </button>
                    <button
                      type="button"
                      class="mini-tonal-btn"
                      onclick={resetActiveDocToAutoScrubbed}
                    >
                      Reset
                    </button>
                  </div>
                </div>

                <textarea
                  bind:this={editorEl}
                  bind:value={editableOverrides[activeDoc.id]}
                  class="scrubbed-editor"
                  spellcheck="false"
                  aria-label="Editable scrubbed text for {activeDoc.filename}"
                ></textarea>
              </div>
            {/if}
          </div>
        {:else}
          <div class="comparison-grid">
            <div class="preview-pane pane-raw">
              <div class="pane-header">
                <span class="pane-title">Original Message Text</span>
                <span class="pane-tag tag-local">Local Input</span>
              </div>
              <div class="raw-text-box">{pendingMessage || '(No prompt text entered)'}</div>
            </div>

            <div class="preview-pane pane-scrubbed">
              <div class="pane-header">
                <span class="pane-title">Auto-Scrubbed Message Preview</span>
                <span class="pane-tag tag-safe">Sent When Scrubbing Enabled</span>
              </div>
              <div class="raw-text-box">{promptPreview.scrubbed || '(No prompt text entered)'}</div>
            </div>
          </div>
        {/if}

        {#if documents.length > 0 && pendingMessage.trim().length > 0}
          <div class="prompt-companion-box">
            <span class="prompt-companion-label">Accompanying Question:</span>
            <span class="prompt-companion-text">
              {useScrubbed ? promptPreview.scrubbed : pendingMessage}
            </span>
          </div>
        {/if}

        <div class="payload-mode-box" class:is-unredacted={!useScrubbed}>
          <label class="toggle-control">
            <input
              type="checkbox"
              checked={useScrubbed}
              onchange={(e) => (useScrubbed = (e.currentTarget as HTMLInputElement).checked)}
            />
            <span class="m3-switch-track" aria-hidden="true">
              <span class="m3-switch-thumb"></span>
            </span>
            <span class="toggle-copy">
              {#if useScrubbed}
                <strong>Send Scrubbed &amp; Edited Text (Recommended):</strong>
                Personal identifiers remain masked with placeholders before invoking the AI CLI.
              {:else}
                <strong>Warning — Sending Raw Unredacted Text:</strong>
                Original personal/medical identifiers will be included in the external AI CLI prompt.
              {/if}
            </span>
          </label>
        </div>
      </div>

      <footer class="dialog-footer">
        <button type="button" class="m3-text-btn" onclick={onClose}>Cancel</button>
        <button
          type="button"
          class="m3-filled-btn"
          class:is-danger={!useScrubbed}
          onclick={handleApprove}
        >
          <svg viewBox="0 0 20 20" fill="none" width="16" height="16" aria-hidden="true">
            <path
              d="M4.5 10.5L8.25 14.25L15.75 6.25"
              stroke="currentColor"
              stroke-width="2"
              stroke-linecap="round"
              stroke-linejoin="round"
            />
          </svg>
          <span>Approve &amp; Send to AI CLI</span>
        </button>
      </footer>
    </div>
  </div>
{/if}

<style>
  .m3-dialog-scrim {
    position: fixed;
    inset: 0;
    z-index: 950;
    background: rgba(16, 24, 24, 0.5);
    backdrop-filter: blur(4px);
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 20px;
  }

  .m3-dialog-surface {
    width: min(980px, 100%);
    max-height: calc(100vh - 40px);
    background: var(--md-sys-color-surface-container-high, #e3e9e8);
    color: var(--md-sys-color-on-surface, #161d1d);
    border: 1px solid var(--md-sys-color-outline-variant, #bec9c8);
    border-radius: var(--md-sys-shape-corner-extra-large, 28px);
    box-shadow: 0 24px 48px rgba(0, 0, 0, 0.22);
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }

  .dialog-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 14px;
    padding: 20px 24px 16px;
    border-bottom: 1px solid var(--md-sys-color-outline-variant, #bec9c8);
  }

  .header-title-group {
    display: flex;
    align-items: center;
    gap: 14px;
  }

  .shield-badge {
    width: 40px;
    height: 40px;
    border-radius: 14px;
    background: var(--md-sys-color-primary-container, #9cf1f0);
    color: var(--md-sys-color-on-primary-container, #002020);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }

  .dialog-title {
    margin: 0;
    font-size: 1.12rem;
    font-weight: 700;
    color: var(--md-sys-color-on-surface, #161d1d);
  }

  .dialog-subtitle {
    margin: 2px 0 0;
    font-size: 0.8rem;
    color: var(--md-sys-color-on-surface-variant, #3f4948);
  }

  .header-right {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-shrink: 0;
  }

  .total-masked-chip {
    padding: 5px 12px;
    border-radius: var(--md-sys-shape-corner-full, 9999px);
    font-size: 0.76rem;
    font-weight: 700;
    background: var(--md-sys-color-surface-container-highest, #dde4e3);
    color: var(--md-sys-color-on-surface-variant, #3f4948);
  }

  .total-masked-chip.has-detections {
    background: var(--md-sys-color-primary-container, #9cf1f0);
    color: var(--md-sys-color-on-primary-container, #002020);
  }

  .close-icon-btn {
    width: 34px;
    height: 34px;
    border-radius: var(--md-sys-shape-corner-full, 9999px);
    border: 0;
    background: transparent;
    color: var(--md-sys-color-on-surface-variant, #3f4948);
    font-size: 1.25rem;
    line-height: 1;
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }

  .close-icon-btn:hover {
    background: var(--md-sys-color-surface-container-highest, #dde4e3);
    color: var(--md-sys-color-on-surface, #161d1d);
  }

  /* M3 Filter Chips Strip */
  .pii-filter-strip {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    padding: 12px 24px;
    background: var(--md-sys-color-surface-container, #e9efee);
    border-bottom: 1px solid var(--md-sys-color-outline-variant, #bec9c8);
  }

  .m3-filter-chip {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 4px 11px;
    border-radius: var(--md-sys-shape-corner-small, 8px);
    background: var(--md-sys-color-surface-container-lowest, #ffffff);
    border: 1px solid var(--md-sys-color-outline-variant, #bec9c8);
    opacity: 0.62;
    font-size: 0.74rem;
  }

  .m3-filter-chip.is-selected {
    opacity: 1;
    background: var(--md-sys-color-secondary-container, #cce8e7);
    border-color: transparent;
    color: var(--md-sys-color-on-secondary-container, #051f1f);
  }

  .filter-check {
    font-weight: 800;
    font-size: 0.72rem;
  }

  .pii-chip-code {
    font-family: var(--font-mono, ui-monospace, monospace);
    font-size: 0.72rem;
    font-weight: 700;
  }

  .pii-chip-count {
    font-weight: 700;
  }

  /* Dialog Body */
  .dialog-body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 16px 24px;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .doc-toolbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    flex-wrap: wrap;
  }

  .doc-tabs {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .doc-tab-btn {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    padding: 6px 13px;
    border-radius: var(--md-sys-shape-corner-full, 9999px);
    border: 1px solid var(--md-sys-color-outline-variant, #bec9c8);
    background: var(--md-sys-color-surface-container-lowest, #ffffff);
    color: var(--md-sys-color-on-surface-variant, #3f4948);
    font-size: 0.8rem;
    font-weight: 600;
  }

  .doc-tab-btn.is-active {
    background: var(--md-sys-color-primary-container, #9cf1f0);
    border-color: var(--md-sys-color-primary, #006a6a);
    color: var(--md-sys-color-on-primary-container, #002020);
  }

  .tab-filename {
    max-width: 210px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .tab-count {
    padding: 1px 6px;
    border-radius: 999px;
    background: rgba(0, 106, 106, 0.14);
    font-size: 0.7rem;
    font-weight: 700;
  }

  /* M3 Segmented Button Group */
  .m3-segmented-group {
    display: inline-flex;
    border-radius: var(--md-sys-shape-corner-full, 9999px);
    border: 1px solid var(--md-sys-color-outline, #6f7979);
    overflow: hidden;
    background: var(--md-sys-color-surface-container-lowest, #ffffff);
  }

  .seg-btn {
    padding: 6px 13px;
    border: 0;
    border-right: 1px solid var(--md-sys-color-outline-variant, #bec9c8);
    background: transparent;
    color: var(--md-sys-color-on-surface-variant, #3f4948);
    font-size: 0.76rem;
    font-weight: 600;
  }

  .seg-btn:last-child {
    border-right: 0;
  }

  .seg-btn.is-selected {
    background: var(--md-sys-color-secondary-container, #cce8e7);
    color: var(--md-sys-color-on-secondary-container, #051f1f);
  }

  /* Comparison Grid */
  .comparison-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 12px;
    min-height: 250px;
  }

  .comparison-grid.single-col {
    grid-template-columns: 1fr;
  }

  .preview-pane {
    display: flex;
    flex-direction: column;
    border-radius: var(--md-sys-shape-corner-large, 16px);
    border: 1px solid var(--md-sys-color-outline-variant, #bec9c8);
    overflow: hidden;
    background: var(--md-sys-color-surface-container-lowest, #ffffff);
  }

  .pane-scrubbed {
    border-color: var(--md-sys-color-primary, #006a6a);
  }

  .pane-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 9px 14px;
    background: var(--md-sys-color-surface-container-low, #eff5f4);
    border-bottom: 1px solid var(--md-sys-color-outline-variant, #bec9c8);
    flex-wrap: wrap;
  }

  .pane-scrubbed .pane-header {
    background: color-mix(in srgb, var(--md-sys-color-primary-container, #9cf1f0) 40%, #ffffff);
  }

  .pane-title {
    font-size: 0.78rem;
    font-weight: 700;
    color: var(--md-sys-color-on-surface, #161d1d);
  }

  .pane-tag {
    font-size: 0.69rem;
    font-weight: 700;
    padding: 2px 8px;
    border-radius: 999px;
  }

  .tag-local {
    background: var(--md-sys-color-surface-container-highest, #dde4e3);
    color: var(--md-sys-color-on-surface-variant, #3f4948);
  }

  .tag-safe {
    background: var(--md-sys-color-primary-container, #9cf1f0);
    color: var(--md-sys-color-on-primary-container, #002020);
  }

  .quick-mask-tools {
    display: flex;
    align-items: center;
    gap: 5px;
  }

  .mini-tonal-btn {
    padding: 3px 9px;
    border-radius: var(--md-sys-shape-corner-full, 9999px);
    border: 0;
    background: var(--md-sys-color-secondary-container, #cce8e7);
    color: var(--md-sys-color-on-secondary-container, #051f1f);
    font-size: 0.7rem;
    font-weight: 700;
  }

  .mini-tonal-btn:hover {
    filter: brightness(0.95);
  }

  .raw-text-box {
    flex: 1;
    min-height: 220px;
    max-height: 320px;
    overflow-y: auto;
    padding: 12px 14px;
    white-space: pre-wrap;
    word-break: break-word;
    font-family: var(--font-mono, ui-monospace, monospace);
    font-size: 0.8rem;
    line-height: 1.55;
    color: var(--md-sys-color-on-surface, #161d1d);
  }

  .raw-text-box :global(.pii-highlight-mark) {
    background: var(--md-sys-color-warning-container, #fef3c7);
    color: var(--md-sys-color-on-warning-container, #78350f);
    padding: 1px 4px;
    border-radius: 4px;
    font-weight: 700;
  }

  .scrubbed-editor {
    flex: 1;
    min-height: 220px;
    max-height: 320px;
    padding: 12px 14px;
    border: 0;
    resize: none;
    outline: none;
    background: var(--md-sys-color-surface-container-lowest, #ffffff);
    color: var(--md-sys-color-on-surface, #161d1d);
    font-family: var(--font-mono, ui-monospace, monospace);
    font-size: 0.8rem;
    line-height: 1.55;
  }

  .prompt-companion-box {
    padding: 10px 14px;
    border-radius: var(--md-sys-shape-corner-medium, 12px);
    background: var(--md-sys-color-surface-container-lowest, #ffffff);
    border: 1px solid var(--md-sys-color-outline-variant, #bec9c8);
    font-size: 0.81rem;
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
  }

  .prompt-companion-label {
    font-weight: 700;
    color: var(--md-sys-color-primary, #006a6a);
  }

  .prompt-companion-text {
    color: var(--md-sys-color-on-surface, #161d1d);
  }

  /* M3 Switch Row */
  .payload-mode-box {
    padding: 12px 16px;
    border-radius: var(--md-sys-shape-corner-large, 16px);
    background: var(--md-sys-color-surface-container-lowest, #ffffff);
    border: 1px solid var(--md-sys-color-outline-variant, #bec9c8);
  }

  .payload-mode-box.is-unredacted {
    background: var(--md-sys-color-error-container, #ffdad6);
    border-color: var(--md-sys-color-error, #ba1a1a);
    color: var(--md-sys-color-on-error-container, #410002);
  }

  .toggle-control {
    display: flex;
    align-items: center;
    gap: 12px;
    cursor: pointer;
  }

  .toggle-control input {
    position: absolute;
    opacity: 0;
    pointer-events: none;
  }

  .m3-switch-track {
    width: 44px;
    height: 24px;
    border-radius: 9999px;
    background: var(--md-sys-color-surface-container-highest, #dde4e3);
    border: 2px solid var(--md-sys-color-outline, #6f7979);
    position: relative;
    flex-shrink: 0;
    transition: background 0.16s ease, border-color 0.16s ease;
  }

  .m3-switch-thumb {
    width: 14px;
    height: 14px;
    border-radius: 50%;
    background: var(--md-sys-color-outline, #6f7979);
    position: absolute;
    top: 3px;
    left: 3px;
    transition: transform 0.16s ease, background 0.16s ease;
  }

  .toggle-control input:checked + .m3-switch-track {
    background: var(--md-sys-color-primary, #006a6a);
    border-color: var(--md-sys-color-primary, #006a6a);
  }

  .toggle-control input:checked + .m3-switch-track .m3-switch-thumb {
    transform: translateX(20px);
    background: var(--md-sys-color-on-primary, #ffffff);
  }

  .toggle-copy {
    font-size: 0.81rem;
    line-height: 1.45;
  }

  /* Dialog Footer (M3 Text + Filled Buttons) */
  .dialog-footer {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 10px;
    padding: 14px 24px 18px;
    border-top: 1px solid var(--md-sys-color-outline-variant, #bec9c8);
    background: var(--md-sys-color-surface-container, #e9efee);
  }

  .m3-text-btn {
    padding: 9px 18px;
    border-radius: var(--md-sys-shape-corner-full, 9999px);
    border: 0;
    background: transparent;
    color: var(--md-sys-color-primary, #006a6a);
    font-size: 0.85rem;
    font-weight: 700;
  }

  .m3-text-btn:hover {
    background: color-mix(in srgb, var(--md-sys-color-primary, #006a6a) 10%, transparent);
  }

  .m3-filled-btn {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    padding: 10px 22px;
    border-radius: var(--md-sys-shape-corner-full, 9999px);
    border: 0;
    background: var(--md-sys-color-primary, #006a6a);
    color: var(--md-sys-color-on-primary, #ffffff);
    font-size: 0.85rem;
    font-weight: 700;
  }

  .m3-filled-btn.is-danger {
    background: var(--md-sys-color-error, #ba1a1a);
    color: #ffffff;
  }

  .m3-filled-btn:hover {
    filter: brightness(1.06);
    box-shadow: 0 2px 6px rgba(0, 0, 0, 0.18);
  }

  @media (max-width: 780px) {
    .comparison-grid {
      grid-template-columns: 1fr;
    }
  }
</style>
