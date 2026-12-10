<script lang="ts">
  import type { DocumentAttachment, ModelOption } from '../types';

  interface Props {
    disabled: boolean;
    isStreaming: boolean;
    piiScrubbingEnabled: boolean;
    pendingDocs: DocumentAttachment[];
    onUploadFiles: (files: File[]) => Promise<void>;
    onRemoveDoc: (docId: string) => void;
    onPreviewRedaction: (doc: DocumentAttachment) => void;
    onSend: (text: string) => void;
    /** The unsent question. Bindable so the parent can hand a cancelled message back. */
    draft?: string;
    /** Name of the AI CLI the next message goes to. */
    providerName?: string;
    /** Models the active CLI offers; empty when it only has its own default. */
    modelOptions?: ModelOption[];
    /** Chosen model id; '' means the CLI's default. */
    selectedModel?: string;
    modelsLoading?: boolean;
    onSelectModel?: (modelId: string) => void;
  }

  let {
    disabled,
    isStreaming,
    piiScrubbingEnabled,
    pendingDocs,
    onUploadFiles,
    onRemoveDoc,
    onPreviewRedaction,
    onSend,
    draft: messageText = $bindable(''),
    providerName = '',
    modelOptions = [],
    selectedModel = '',
    modelsLoading = false,
    onSelectModel
  }: Props = $props();

  // A saved model the CLI no longer lists is still shown, so the picker never lies about it.
  let pickerOptions = $derived(
    selectedModel && !modelOptions.some((o) => o.id === selectedModel)
      ? [...modelOptions, { id: selectedModel, label: selectedModel }]
      : modelOptions
  );

  const ACCEPTED_EXTENSIONS = new Set(['pdf', 'png', 'jpg', 'jpeg', 'docx']);
  let isDragging = $state(false);
  let dragCounter = $state(0);
  let isUploading = $state(false);
  let uploadNotice = $state<string | null>(null);

  let fileInputEl: HTMLInputElement | undefined = $state(undefined);
  let textareaEl: HTMLTextAreaElement | undefined = $state(undefined);

  let canSend = $derived(
    !disabled &&
      !isStreaming &&
      !isUploading &&
      (messageText.trim().length > 0 || pendingDocs.length > 0)
  );

  // Re-fit the textarea when the draft changes from outside (e.g. restored after Cancel).
  $effect(() => {
    void messageText;
    queueMicrotask(resizeTextarea);
  });

  function resizeTextarea(): void {
    if (!textareaEl) return;
    textareaEl.style.height = 'auto';
    const nextHeight = Math.min(Math.max(textareaEl.scrollHeight, 44), 176);
    textareaEl.style.height = `${nextHeight}px`;
  }

  function getFileExtension(name: string): string {
    const idx = name.lastIndexOf('.');
    if (idx === -1) return '';
    return name.slice(idx + 1).toLowerCase();
  }

  function formatDocTypeLabel(doc: DocumentAttachment): string {
    const ext = getFileExtension(doc.filename);
    if (ext === 'pdf' || doc.fileType === 'pdf') return 'PDF';
    if (ext === 'docx' || doc.fileType === 'docx') return 'DOCX';
    if (ext === 'png') return 'PNG OCR';
    if (ext === 'jpg' || ext === 'jpeg') return 'JPG OCR';
    if (doc.fileType === 'image') return 'IMG OCR';
    return (doc.fileType || 'DOC').toUpperCase();
  }

  function countPiiMatches(doc: DocumentAttachment): number {
    return doc.redactions.reduce((total, item) => total + (item.count || 1), 0);
  }

  function formatCharCount(doc: DocumentAttachment): string {
    const chars = doc.charCount || doc.rawText.length;
    if (chars >= 1000) {
      return `${(chars / 1000).toFixed(1)}k chars`;
    }
    return `${chars} chars`;
  }

  async function processIncomingFiles(rawFiles: FileList | File[] | null): Promise<void> {
    if (!rawFiles || disabled || isStreaming) return;
    const list = Array.from(rawFiles);
    if (list.length === 0) return;

    const valid: File[] = [];
    const rejected: string[] = [];

    for (const file of list) {
      const ext = getFileExtension(file.name);
      if (ACCEPTED_EXTENSIONS.has(ext)) {
        valid.push(file);
      } else {
        rejected.push(file.name);
      }
    }

    if (rejected.length > 0) {
      uploadNotice = `Unsupported format skipped (${rejected.join(', ')}). Accepted: .pdf, .png, .jpg, .docx`;
    } else {
      uploadNotice = null;
    }

    if (valid.length === 0) return;

    isUploading = true;
    try {
      await onUploadFiles(valid);
    } catch (err) {
      uploadNotice =
        err instanceof Error
          ? err.message
          : typeof err === 'string'
            ? err
            : 'Document ingestion failed.';
    } finally {
      isUploading = false;
    }
  }

  function openFilePicker(): void {
    if (disabled || isStreaming || isUploading) return;
    fileInputEl?.click();
  }

  async function handleFileInputChange(event: Event): Promise<void> {
    const target = event.currentTarget as HTMLInputElement;
    const files = target.files ? Array.from(target.files) : [];
    target.value = '';
    await processIncomingFiles(files);
  }

  function handleDragEnter(event: DragEvent): void {
    event.preventDefault();
    if (disabled || isStreaming) return;
    dragCounter += 1;
    isDragging = true;
  }

  function handleDragOver(event: DragEvent): void {
    event.preventDefault();
    if (disabled || isStreaming) return;
    if (event.dataTransfer) {
      event.dataTransfer.dropEffect = 'copy';
    }
    isDragging = true;
  }

  function handleDragLeave(event: DragEvent): void {
    event.preventDefault();
    dragCounter = Math.max(0, dragCounter - 1);
    if (dragCounter === 0) {
      isDragging = false;
    }
  }

  async function handleDrop(event: DragEvent): Promise<void> {
    event.preventDefault();
    dragCounter = 0;
    isDragging = false;
    if (disabled || isStreaming) return;
    await processIncomingFiles(event.dataTransfer?.files ?? null);
  }

  function submitMessage(): void {
    if (!canSend) return;
    // An empty question with attachments is fine: the parent supplies the default prompt.
    const payload = messageText.trim();
    messageText = '';
    uploadNotice = null;
    onSend(payload);
  }

  function handleKeydown(event: KeyboardEvent): void {
    if (event.key === 'Enter' && !event.shiftKey && !event.isComposing) {
      event.preventDefault();
      submitMessage();
    }
  }
</script>

<div
  class="composer-outer"
  ondragenter={handleDragEnter}
  ondragover={handleDragOver}
  ondragleave={handleDragLeave}
  ondrop={handleDrop}
  role="region"
  aria-label="Health question and lab document composer"
>
  <input
    bind:this={fileInputEl}
    type="file"
    class="sr-only-file-input"
    accept=".pdf,.png,.jpg,.jpeg,.docx"
    multiple
    onchange={handleFileInputChange}
    tabindex="-1"
    aria-hidden="true"
  />

  <div class="m3-composer-surface" class:is-disabled={disabled} class:is-dragging={isDragging}>
    {#if isDragging}
      <div class="dropzone-overlay" aria-live="polite">
        <div class="dropzone-inner">
          <svg viewBox="0 0 24 24" fill="none" width="24" height="24" aria-hidden="true">
            <path
              d="M12 16V6M12 6L8 10M12 6L16 10M4.5 16.5V18C4.5 19.1 5.4 20 6.5 20H17.5C18.6 20 19.5 19.1 19.5 18V16.5"
              stroke="currentColor"
              stroke-width="2"
              stroke-linecap="round"
              stroke-linejoin="round"
            />
          </svg>
          <div>
            <div class="dropzone-title">Drop lab report or clinical note to extract locally</div>
            <div class="dropzone-sub">Supports .PDF, scanned .PNG/.JPG (local OCR) &amp; .DOCX</div>
          </div>
        </div>
      </div>
    {/if}

    {#if uploadNotice}
      <div class="upload-notice" role="status">
        <span>{uploadNotice}</span>
        <button
          type="button"
          class="notice-dismiss"
          onclick={() => (uploadNotice = null)}
          aria-label="Dismiss notice"
        >
          ×
        </button>
      </div>
    {/if}

    {#if pendingDocs.length > 0 || isUploading}
      <div class="pending-docs-tray" aria-label="Attached documents ready to analyze">
        {#each pendingDocs as doc (doc.id)}
          {@const piiCount = countPiiMatches(doc)}
          <div class="m3-input-chip">
            <span class="doc-chip-type">{formatDocTypeLabel(doc)}</span>
            <div class="doc-chip-info">
              <span class="doc-chip-name" title={doc.filename}>{doc.filename}</span>
              <span class="doc-chip-chars">{formatCharCount(doc)}</span>
            </div>

            <button
              type="button"
              class="doc-pii-chip-btn"
              class:has-pii={piiCount > 0}
              onclick={() => onPreviewRedaction(doc)}
              title="Inspect &amp; edit PII/PHI redaction preview before sending"
            >
              <svg viewBox="0 0 16 16" fill="none" width="12" height="12" aria-hidden="true">
                <path
                  d="M8 1.75L13 3.75V7.6C13 10.7 10.86 13.35 8 14.1C5.14 13.35 3 10.7 3 7.6V3.75L8 1.75Z"
                  stroke="currentColor"
                  stroke-width="1.5"
                />
              </svg>
              {#if piiCount > 0}
                <span>{piiCount} PII masked</span>
              {:else}
                <span>0 PII • Preview</span>
              {/if}
            </button>

            <button
              type="button"
              class="doc-remove-btn"
              onclick={() => onRemoveDoc(doc.id)}
              disabled={isStreaming}
              aria-label="Remove {doc.filename}"
              title="Remove attachment"
            >
              ×
            </button>
          </div>
        {/each}

        {#if isUploading}
          <div class="uploading-pill" aria-live="polite">
            <span class="upload-spinner" aria-hidden="true"></span>
            <span>Extracting text &amp; scrubbing PII locally…</span>
          </div>
        {/if}
      </div>
    {/if}

    <div class="composer-input-row">
      <button
        type="button"
        class="m3-tonal-attach-btn"
        onclick={openFilePicker}
        disabled={disabled || isStreaming || isUploading}
        aria-label="Attach lab report (.pdf, .png, .jpg, .docx)"
        title="Attach Lab Report (.pdf, .png, .jpg, .docx)"
      >
        <svg viewBox="0 0 20 20" fill="none" width="18" height="18" aria-hidden="true">
          <path
            d="M15.17 9.58L9.1 15.65C7.34 17.41 4.49 17.41 2.73 15.65C0.97 13.89 0.97 11.04 2.73 9.28L9.5 2.51C10.67 1.34 12.57 1.34 13.74 2.51C14.91 3.68 14.91 5.58 13.74 6.75L7.32 13.17C6.73 13.76 5.78 13.76 5.2 13.17C4.61 12.58 4.61 11.63 5.2 11.05L10.85 5.4"
            stroke="currentColor"
            stroke-width="1.65"
            stroke-linecap="round"
            stroke-linejoin="round"
          />
        </svg>
      </button>

      <textarea
        bind:this={textareaEl}
        bind:value={messageText}
        oninput={resizeTextarea}
        onkeydown={handleKeydown}
        disabled={disabled || isStreaming}
        rows="1"
        class="composer-textarea"
        placeholder={disabled
          ? 'Please review and accept the Terms & Conditions to start...'
          : pendingDocs.length > 0
            ? 'Ask a specific question about your attached lab report, or press Enter to analyze...'
            : 'Ask a health question or drop a lab report (.pdf, .png, .jpg, .docx)...'}
        aria-label="Health question input"
      ></textarea>

      <button
        type="button"
        class="m3-filled-send-btn"
        onclick={submitMessage}
        disabled={!canSend}
        aria-label="Send message"
        title={isStreaming ? 'Streaming analysis...' : 'Send health question (Enter)'}
      >
        {#if isStreaming}
          <span class="send-spinner" aria-hidden="true"></span>
        {:else}
          <svg viewBox="0 0 20 20" fill="none" width="17" height="17" aria-hidden="true">
            <path
              d="M3.5 10L16.5 3.75L12.75 16.5L9.75 11.25L3.5 10Z"
              stroke="currentColor"
              stroke-width="1.75"
              stroke-linejoin="round"
            />
          </svg>
        {/if}
        <span>{isStreaming ? 'Analyzing' : 'Send'}</span>
      </button>
    </div>

    <div class="composer-statusbar">
      <div class="pii-indicator" class:is-active={piiScrubbingEnabled}>
        <span class="pii-dot" aria-hidden="true"></span>
        {#if piiScrubbingEnabled}
          <span>Auto-masking on — you review every message before it is sent</span>
        {:else}
          <span>Auto-masking off — text is sent as typed, with no review step</span>
        {/if}
      </div>

      <label class="model-picker" title="AI model that answers your next message">
        <svg viewBox="0 0 16 16" fill="none" width="14" height="14" aria-hidden="true">
          <rect x="2.5" y="3" width="11" height="10" rx="2" stroke="currentColor" stroke-width="1.4" />
          <path d="M5.5 7L7 8.5L5.5 10M8.5 10H10.5" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" />
        </svg>
        <span class="model-picker-label">Model</span>
        <select
          class="model-select"
          aria-label="AI model"
          value={selectedModel}
          disabled={isStreaming || !onSelectModel}
          onchange={(e) => onSelectModel?.((e.currentTarget as HTMLSelectElement).value)}
        >
          <option value="">{providerName ? `${providerName} default` : 'CLI default'}</option>
          {#each pickerOptions as option (option.id)}
            <option value={option.id}>{option.label}</option>
          {/each}
        </select>
        {#if modelsLoading}
          <span class="model-picker-loading" aria-live="polite">Loading…</span>
        {/if}
      </label>
      <div class="shortcut-hint">
        <span>Drop PDF / PNG / JPG / DOCX</span>
        <span class="dot-sep">•</span>
        <span><kbd>Enter</kbd> send, <kbd>Shift+Enter</kbd> newline</span>
      </div>
    </div>
  </div>
</div>

<style>
  .composer-outer {
    padding: 8px 16px 12px;
    background: var(--md-sys-color-surface, #f5fbf5);
    flex-shrink: 0;
  }

  .sr-only-file-input {
    position: absolute;
    width: 1px;
    height: 1px;
    opacity: 0;
    pointer-events: none;
  }

  .m3-composer-surface {
    position: relative;
    max-width: 900px;
    margin: 0 auto;
    background: var(--md-sys-color-surface-container-high, #e4eae4);
    border: 1px solid var(--md-sys-color-outline-variant, #c0c9c1);
    border-radius: var(--md-sys-shape-corner-extra-large, 24px);
    padding: 12px 14px 10px;
    transition:
      border-color 0.16s ease,
      box-shadow 0.16s ease,
      background 0.16s ease;
  }

  .m3-composer-surface:focus-within {
    background: var(--md-sys-color-surface-container-lowest, #ffffff);
    border-color: var(--md-sys-color-primary, #006c46);
    box-shadow: 0 2px 10px color-mix(in srgb, var(--md-sys-color-primary, #006c46) 14%, transparent);
  }

  .m3-composer-surface.is-dragging {
    border-color: var(--md-sys-color-primary, #006c46);
  }

  .m3-composer-surface.is-disabled {
    opacity: 0.68;
  }

  /* Drag & Drop Overlay */
  .dropzone-overlay {
    position: absolute;
    inset: 0;
    z-index: 15;
    border-radius: var(--md-sys-shape-corner-extra-large, 24px);
    background: color-mix(in srgb, var(--md-sys-color-primary-container, #8df7be) 92%, #ffffff);
    border: 2px dashed var(--md-sys-color-primary, #006c46);
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 12px;
  }

  .dropzone-inner {
    display: flex;
    align-items: center;
    gap: 12px;
    color: var(--md-sys-color-on-primary-container, #002112);
  }

  .dropzone-title {
    font-size: 0.9rem;
    font-weight: 700;
  }

  .dropzone-sub {
    font-size: 0.77rem;
    opacity: 0.85;
  }

  /* Upload Notice */
  .upload-notice {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    margin-bottom: 10px;
    padding: 7px 12px;
    border-radius: var(--md-sys-shape-corner-medium, 12px);
    background: var(--md-sys-color-warning-container, #fef3c7);
    color: var(--md-sys-color-on-warning-container, #78350f);
    font-size: 0.78rem;
    font-weight: 600;
  }

  .notice-dismiss {
    border: 0;
    background: transparent;
    color: inherit;
    font-size: 1.05rem;
    font-weight: 700;
    padding: 0 4px;
    line-height: 1;
  }

  /* M3 Input Chips Tray */
  .pending-docs-tray {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin-bottom: 10px;
    padding-bottom: 10px;
    border-bottom: 1px solid var(--md-sys-color-outline-variant, #c0c9c1);
  }

  .m3-input-chip {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    padding: 5px 8px 5px 10px;
    border-radius: var(--md-sys-shape-corner-medium, 12px);
    background: var(--md-sys-color-surface-container-lowest, #ffffff);
    border: 1px solid var(--md-sys-color-outline-variant, #c0c9c1);
    max-width: 100%;
  }

  .doc-chip-type {
    padding: 2px 7px;
    border-radius: 6px;
    background: var(--md-sys-color-primary-container, #8df7be);
    color: var(--md-sys-color-on-primary-container, #002112);
    font-size: 0.68rem;
    font-weight: 800;
    letter-spacing: 0.03em;
    flex-shrink: 0;
  }

  .doc-chip-info {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .doc-chip-name {
    font-size: 0.79rem;
    font-weight: 650;
    color: var(--md-sys-color-on-surface, #171d19);
    max-width: 190px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    line-height: 1.25;
  }

  .doc-chip-chars {
    font-size: 0.69rem;
    color: var(--md-sys-color-on-surface-variant, #404943);
    line-height: 1.2;
  }

  .doc-pii-chip-btn {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 4px 10px;
    border-radius: var(--md-sys-shape-corner-full, 9999px);
    background: var(--md-sys-color-surface-container-high, #e4eae4);
    border: 1px solid transparent;
    color: var(--md-sys-color-on-surface-variant, #404943);
    font-size: 0.72rem;
    font-weight: 700;
    transition: background 0.14s ease, color 0.14s ease;
    flex-shrink: 0;
  }

  .doc-pii-chip-btn.has-pii {
    background: var(--md-sys-color-secondary-container, #d0e8d6);
    color: var(--md-sys-color-on-secondary-container, #0b1f14);
  }

  .doc-pii-chip-btn:hover {
    background: var(--md-sys-color-primary-container, #8df7be);
    color: var(--md-sys-color-on-primary-container, #002112);
  }

  .doc-remove-btn {
    width: 22px;
    height: 22px;
    border-radius: 50%;
    border: 0;
    background: transparent;
    color: var(--md-sys-color-on-surface-variant, #404943);
    font-size: 1rem;
    font-weight: 700;
    line-height: 1;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }

  .doc-remove-btn:hover:not(:disabled) {
    background: var(--md-sys-color-error-container, #ffdad6);
    color: var(--md-sys-color-on-error-container, #410002);
  }

  .uploading-pill {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    padding: 6px 12px;
    border-radius: var(--md-sys-shape-corner-full, 9999px);
    background: var(--md-sys-color-primary-container, #8df7be);
    color: var(--md-sys-color-on-primary-container, #002112);
    font-size: 0.76rem;
    font-weight: 600;
  }

  .upload-spinner,
  .send-spinner {
    width: 13px;
    height: 13px;
    border-radius: 50%;
    border: 2px solid currentColor;
    border-right-color: transparent;
    animation: spin 0.75s linear infinite;
  }

  /* Input Row */
  .composer-input-row {
    display: flex;
    align-items: flex-end;
    gap: 10px;
  }

  .m3-tonal-attach-btn {
    width: 40px;
    height: 40px;
    border-radius: var(--md-sys-shape-corner-full, 9999px);
    border: 0;
    background: var(--md-sys-color-secondary-container, #d0e8d6);
    color: var(--md-sys-color-on-secondary-container, #0b1f14);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
    transition: filter 0.14s ease, transform 0.14s ease;
  }

  .m3-tonal-attach-btn:hover:not(:disabled) {
    filter: brightness(0.95);
  }

  .m3-tonal-attach-btn:disabled {
    opacity: 0.45;
  }

  .composer-textarea {
    flex: 1;
    min-height: 40px;
    max-height: 176px;
    padding: 9px 6px;
    border: 0;
    background: transparent;
    resize: none;
    color: var(--md-sys-color-on-surface, #171d19);
    font-size: 0.93rem;
    line-height: 1.48;
    outline: none;
  }

  .composer-textarea::placeholder {
    color: var(--md-sys-color-on-surface-variant, #404943);
  }

  .m3-filled-send-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    height: 40px;
    padding: 0 18px;
    border-radius: var(--md-sys-shape-corner-full, 9999px);
    border: 0;
    background: var(--md-sys-color-primary, #006c46);
    color: var(--md-sys-color-on-primary, #ffffff);
    font-size: 0.84rem;
    font-weight: 700;
    flex-shrink: 0;
    transition: filter 0.14s ease, box-shadow 0.14s ease;
  }

  .m3-filled-send-btn:hover:not(:disabled) {
    filter: brightness(1.06);
    box-shadow: 0 1px 4px rgba(var(--md-sys-color-shadow-rgb), 0.18);
  }

  .m3-filled-send-btn:disabled {
    background: var(--md-sys-color-surface-container-highest, #dee4de);
    color: var(--md-sys-color-on-surface-variant, #404943);
    opacity: 0.6;
  }

  /* Bottom Status Bar */
  .composer-statusbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    margin-top: 8px;
    padding-top: 7px;
    border-top: 1px solid color-mix(in srgb, var(--md-sys-color-outline-variant, #c0c9c1) 65%, transparent);
    font-size: 0.72rem;
    color: var(--md-sys-color-on-surface-variant, #404943);
  }

  .pii-indicator {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    color: var(--md-sys-color-on-warning-container, #78350f);
    font-weight: 600;
  }

  .pii-indicator.is-active {
    color: var(--md-sys-color-primary, #006c46);
  }

  .pii-dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--amber-500);
  }

  .pii-indicator.is-active .pii-dot {
    background: var(--md-sys-color-primary, #006c46);
  }

  .model-picker {
    position: relative;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    flex-shrink: 0;
    margin-left: auto;
    padding: 2px 4px 2px 10px;
    border: 1px solid var(--md-sys-color-outline-variant);
    border-radius: var(--md-sys-shape-corner-small);
    background: var(--md-sys-color-surface-container-lowest);
    color: var(--md-sys-color-on-surface-variant);
    font-size: 0.8rem;
    font-weight: 600;
  }

  .model-picker:focus-within {
    border-color: var(--md-sys-color-primary);
    outline: 1px solid var(--md-sys-color-primary);
  }

  .model-select {
    min-width: 180px;
    max-width: 240px;
    height: 28px;
    padding: 0 22px 0 4px;
    border: 0;
    background: transparent;
    color: var(--md-sys-color-on-surface);
    font: inherit;
    font-weight: 600;
    cursor: pointer;
  }

  .model-select:focus {
    outline: none;
  }

  .model-select:disabled {
    cursor: default;
    opacity: 0.7;
  }

  .model-picker-loading {
    font-weight: 500;
    color: var(--md-sys-color-outline);
  }

  .shortcut-hint {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .shortcut-hint kbd {
    padding: 1px 6px;
    border-radius: 5px;
    background: var(--md-sys-color-surface-container-lowest, #ffffff);
    border: 1px solid var(--md-sys-color-outline-variant, #c0c9c1);
    font-family: var(--font-mono, ui-monospace, monospace);
    font-size: 0.68rem;
  }

  .dot-sep {
    opacity: 0.6;
  }

  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }

  @media (max-width: 1100px) {
    .shortcut-hint {
      display: none;
    }
  }
</style>
