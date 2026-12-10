<script lang="ts">
  import type {
    ChatMessage,
    ConversationDetail,
    DocumentAttachment,
    ProviderId
  } from '../types';
  import {
    parseAndClassifyCitations,
    parseStructuredHealthSections,
    type CitationEntry,
    type HealthSectionCard,
    type ParsedHealthResponse
  } from '../markdown';
  import { formatConversationAsBriefMarkdown, printDoctorBriefPdf } from '../export';

  interface Props {
    conversation: ConversationDetail | null;
    streamingText: string;
    isStreaming: boolean;
    activeProvider: ProviderId;
    onQuickPrompt: (prompt: string) => void;
    onExportBrief: () => void;
    onOpenTerms: () => void;
    onChallengePoint?: (prompt: string) => void;
  }

  let {
    conversation,
    streamingText,
    isStreaming,
    activeProvider,
    onQuickPrompt,
    onExportBrief,
    onOpenTerms,
    onChallengePoint
  }: Props = $props();

  let scrollContainer: HTMLDivElement | undefined = $state(undefined);
  let checkedPrepQuestions = $state<Record<string, boolean>>({});
  let collapsedXaiCards = $state<Record<string, boolean>>({});

  const STARTER_PROMPTS = [
    {
      badge: 'Lab Panel Breakdown',
      prompt: 'Explain my CBC & Lipid Panel results in plain language with journal references',
      hint: 'Compare biomarkers against clinical reference ranges with XAI reasoning & peer-reviewed citations'
    },
    {
      badge: 'Tindakan Pertama',
      prompt: 'What Tindakan Pertama should I take before seeing my doctor?',
      hint: 'Safe initial preparation steps, red-flag ER warnings & official clinical guidelines'
    },
    {
      badge: 'Doctor Visit Prep',
      prompt: 'Prepare 5 questions for my upcoming blood sugar consultation',
      hint: 'Interactive checklist for elevated HbA1c, fasting glucose & follow-up labs'
    }
  ] as const;

  const PROVIDER_LABELS: Record<string, string> = {
    antigravity: 'Antigravity CLI',
    claude: 'Claude Code',
    codex: 'Codex CLI',
    gemini: 'Gemini CLI'
  };

  let hasMessages = $derived(Boolean(conversation && conversation.messages.length > 0));
  let showWelcome = $derived(!hasMessages && !isStreaming);

  let docsById = $derived.by(() => {
    const map = new Map<string, DocumentAttachment>();
    if (conversation?.documents) {
      for (const doc of conversation.documents) {
        map.set(doc.id, doc);
      }
    }
    return map;
  });

  const EMPTY_PARSED: ParsedHealthResponse = {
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

  let parsedStreaming = $derived<ParsedHealthResponse>(
    isStreaming && streamingText.trim().length > 0
      ? parseStructuredHealthSections(streamingText)
      : EMPTY_PARSED
  );

  $effect(() => {
    const msgCount = conversation?.messages.length ?? 0;
    const streamLen = streamingText.length;
    const streaming = isStreaming;
    if ((msgCount > 0 || streamLen > 0 || streaming) && scrollContainer) {
      queueMicrotask(() => {
        if (scrollContainer) {
          scrollContainer.scrollTop = scrollContainer.scrollHeight;
        }
      });
    }
  });

  function formatProviderName(id: string | null | undefined): string {
    if (!id) return PROVIDER_LABELS[activeProvider] ?? 'AI CLI';
    const key = id.toLowerCase();
    return PROVIDER_LABELS[key] ?? id;
  }

  function formatTimestamp(iso: string): string {
    if (!iso) return '';
    const d = new Date(iso);
    if (Number.isNaN(d.getTime())) return '';
    return d.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
  }

  function formatDocBadgeType(doc: DocumentAttachment): string {
    const ext = doc.filename.split('.').pop()?.toLowerCase() ?? '';
    if (ext === 'pdf' || doc.fileType === 'pdf') return 'PDF';
    if (ext === 'docx' || doc.fileType === 'docx') return 'DOCX';
    if (['png', 'jpg', 'jpeg'].includes(ext) || doc.fileType === 'image') return 'OCR IMG';
    return doc.fileType.toUpperCase() || 'DOC';
  }

  function resolveAttachments(msg: ChatMessage): DocumentAttachment[] {
    if (!msg.attachmentIds || msg.attachmentIds.length === 0) return [];
    const found: DocumentAttachment[] = [];
    for (const id of msg.attachmentIds) {
      const doc = docsById.get(id);
      if (doc) found.push(doc);
    }
    return found;
  }

  function countRedactions(doc: DocumentAttachment): number {
    return doc.redactions.reduce((acc, item) => acc + (item.count || 1), 0);
  }

  function questionKey(messageId: string, idx: number): string {
    return `${messageId}::q${idx}`;
  }

  function toggleQuestion(messageId: string, idx: number): void {
    const key = questionKey(messageId, idx);
    checkedPrepQuestions[key] = !checkedPrepQuestions[key];
  }

  function countCheckedForCard(messageId: string, section: HealthSectionCard): number {
    let count = 0;
    for (let i = 0; i < section.checklistItems.length; i++) {
      if (checkedPrepQuestions[questionKey(messageId, i)]) count++;
    }
    return count;
  }

  function isXaiExpanded(messageId: string): boolean {
    return !collapsedXaiCards[messageId];
  }

  function toggleXaiCard(messageId: string): void {
    collapsedXaiCards[messageId] = !collapsedXaiCards[messageId];
  }

  function handleChallenge(prompt: string): void {
    if (isStreaming) return;
    if (onChallengePoint) {
      onChallengePoint(prompt);
    } else {
      onQuickPrompt(prompt);
    }
  }

  function getProvenanceDocCount(msgIndex: number | null): number {
    if (!conversation) return 0;
    if (msgIndex !== null) {
      // Check nearest preceding user message for attachments first
      for (let i = msgIndex - 1; i >= 0; i--) {
        const candidate = conversation.messages[i];
        if (candidate.role === 'user') {
          if (candidate.attachmentIds && candidate.attachmentIds.length > 0) {
            return candidate.attachmentIds.length;
          }
          break;
        }
      }
    }
    return conversation.documents.length;
  }

  function summarizeEvidenceQuality(parsed: ParsedHealthResponse): {
    verifiedCount: number;
    journalCount: number;
    guidelineCount: number;
    blockedCount: number;
    unverifiedCount: number;
  } {
    const citations = parsed.citations;
    let journalCount = 0;
    let guidelineCount = 0;
    let blockedCount = 0;
    let unverifiedCount = 0;

    for (const c of citations) {
      if (c.tier === 'journal') journalCount++;
      else if (c.tier === 'guideline') guidelineCount++;
      else if (c.tier === 'blocked_blog') blockedCount++;
      else unverifiedCount++;
    }

    return {
      verifiedCount: journalCount + guidelineCount,
      journalCount,
      guidelineCount,
      blockedCount,
      unverifiedCount
    };
  }

  function getSectionCitations(section: HealthSectionCard): CitationEntry[] {
    if (section.citations && section.citations.length > 0) {
      return section.citations;
    }
    return parseAndClassifyCitations(section.rawMarkdown);
  }

  function handlePrintPdf(): void {
    if (!conversation) return;
    const briefMd = formatConversationAsBriefMarkdown(conversation);
    printDoctorBriefPdf(conversation.title || 'Health Consultation Brief', briefMd);
  }
</script>

{#snippet hcaiTrustHeader(
  parsed: ParsedHealthResponse,
  providerId: string | null | undefined,
  docCount: number,
  createdAt: string | null,
  liveStreaming: boolean
)}
  {@const evidence = summarizeEvidenceQuality(parsed)}
  <header class="hcai-trust-header" aria-label="AI Trust and Evidence Calibration">
    <div class="hcai-identity">
      <div class="assistant-avatar" class:pulse-avatar={liveStreaming} aria-hidden="true">
        <svg viewBox="0 0 20 20" fill="none" width="15" height="15">
          <path
            d="M10 3V17M3 10H17"
            stroke="currentColor"
            stroke-width="2.1"
            stroke-linecap="round"
          />
        </svg>
      </div>
      <span class="assistant-label">
        {liveStreaming ? `Analyzing via ${formatProviderName(providerId)}` : 'Clinical Prep Assistant'}
      </span>
      {#if createdAt && !liveStreaming}
        <span class="assistant-time">{formatTimestamp(createdAt)}</span>
      {/if}
    </div>

    <div class="hcai-chips-row">
      <!-- Provider Assist Chip -->
      <span class="m3-assist-chip chip-provider">
        <svg viewBox="0 0 16 16" fill="none" width="13" height="13" aria-hidden="true">
          <rect x="2.5" y="3" width="11" height="10" rx="2" stroke="currentColor" stroke-width="1.4" />
          <path d="M5.5 7L7 8.5L5.5 10M8.5 10H10.5" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" />
        </svg>
        <span>{formatProviderName(providerId)}</span>
      </span>

      <!-- Data Provenance Assist Chip -->
      <span class="m3-assist-chip" class:chip-provenance-doc={docCount > 0} class:chip-provenance-general={docCount === 0}>
        <svg viewBox="0 0 16 16" fill="none" width="13" height="13" aria-hidden="true">
          <path
            d="M4.5 2.5H9.5L12.5 5.5V13.5H4.5C3.95 13.5 3.5 13.05 3.5 12.5V3.5C3.5 2.95 3.95 2.5 4.5 2.5Z"
            stroke="currentColor"
            stroke-width="1.4"
          />
          <path d="M6 8.5H10M6 10.75H8.75" stroke="currentColor" stroke-width="1.35" stroke-linecap="round" />
        </svg>
        {#if docCount > 0}
          <span>Based on {docCount} attached {docCount === 1 ? 'document' : 'documents'}</span>
        {:else}
          <span>General Health Query</span>
        {/if}
      </span>

      <!-- Evidence Quality Assist Chip -->
      {#if liveStreaming}
        <span class="m3-assist-chip chip-streaming">
          <span class="streaming-dot" aria-hidden="true"></span>
          <span>Streaming live</span>
        </span>
      {:else if evidence.verifiedCount > 0}
        <span class="m3-assist-chip chip-evidence-verified">
          <svg viewBox="0 0 16 16" fill="none" width="13" height="13" aria-hidden="true">
            <path
              d="M8 1.75L13 3.75V7.6C13 10.7 10.86 13.35 8 14.1C5.14 13.35 3 10.7 3 7.6V3.75L8 1.75Z"
              stroke="currentColor"
              stroke-width="1.45"
            />
            <path d="M5.8 8.1L7.25 9.55L10.35 6.45" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" />
          </svg>
          <span>
            {evidence.verifiedCount} Peer-Reviewed / Guideline {evidence.verifiedCount === 1 ? 'Source' : 'Sources'}
          </span>
        </span>
        {#if evidence.blockedCount > 0}
          <span class="m3-assist-chip chip-evidence-blocked">
            <span>{evidence.blockedCount} Non-Journal Blocked</span>
          </span>
        {/if}
      {:else}
        <span class="m3-assist-chip chip-evidence-missing">
          <svg viewBox="0 0 16 16" fill="none" width="13" height="13" aria-hidden="true">
            <path d="M8 2.25L14.25 13H1.75L8 2.25Z" stroke="currentColor" stroke-width="1.4" stroke-linejoin="round" />
            <path d="M8 6.25V9.25" stroke="currentColor" stroke-width="1.45" stroke-linecap="round" />
            <circle cx="8" cy="11.15" r="0.75" fill="currentColor" />
          </svg>
          <span>No Verified Journal Citation Found</span>
        </span>
      {/if}
    </div>
  </header>
{/snippet}

{#snippet clinicalResponseCards(parsed: ParsedHealthResponse, messageId: string)}
  {#if parsed.hasStructuredSections}
    {#if parsed.introHtml}
      <div class="assistant-intro chat-markdown">
        {@html parsed.introHtml}
      </div>
    {/if}

    <div class="clinical-cards-stack">
      {#each parsed.sections as section (section.kind + section.title)}
        {#if section.kind === 'xai_reasoning'}
          {@const expanded = isXaiExpanded(messageId)}
          <section class="m3-card clinical-card clinical-card-xai_reasoning">
            <header class="clinical-card-header xai-header">
              <div class="clinical-card-title-row">
                <span class="clinical-step-pill">{section.numberLabel}</span>
                <div class="clinical-card-headings">
                  <div class="xai-title-badge-row">
                    <h3 class="clinical-card-title">{section.title}</h3>
                    <span class="xai-kicker-chip">Why this output?</span>
                  </div>
                  <p class="clinical-card-subtitle">{section.subtitle}</p>
                </div>
              </div>

              <button
                type="button"
                class="m3-tonal-btn xai-toggle-btn"
                aria-expanded={expanded}
                onclick={() => toggleXaiCard(messageId)}
              >
                <span>{expanded ? 'Hide reasoning' : 'Inspect reasoning'}</span>
                <svg
                  class="xai-chevron"
                  class:is-rotated={expanded}
                  viewBox="0 0 20 20"
                  fill="none"
                  width="16"
                  height="16"
                  aria-hidden="true"
                >
                  <path
                    d="M5.5 7.75L10 12.25L14.5 7.75"
                    stroke="currentColor"
                    stroke-width="1.8"
                    stroke-linecap="round"
                    stroke-linejoin="round"
                  />
                </svg>
              </button>
            </header>

            {#if expanded}
              <div class="clinical-card-body chat-markdown xai-card-body">
                <div class="xai-calibration-strip">
                  <span class="xai-pillar-pill">Biomarker Triggers</span>
                  <span class="xai-pillar-pill">Confidence Calibration</span>
                  <span class="xai-pillar-pill">AI Limitations &amp; Missing Clinical Context</span>
                </div>
                {#if section.html}
                  {@html section.html}
                {:else}
                  <p class="streaming-section-placeholder">Explaining reasoning &amp; uncertainty boundaries…</p>
                {/if}
              </div>
            {/if}
          </section>
        {:else if section.kind === 'clinical_sources'}
          {@const sectionCitations = getSectionCitations(section)}
          <section class="m3-card clinical-card clinical-card-clinical_sources">
            <header class="clinical-card-header">
              <div class="clinical-card-title-row">
                <span class="clinical-step-pill">{section.numberLabel}</span>
                <div class="clinical-card-headings">
                  <h3 class="clinical-card-title">{section.title}</h3>
                  <p class="clinical-card-subtitle">{section.subtitle}</p>
                </div>
              </div>

              <span class="clinical-domain-tag tag-sources">
                Zero-Blog Verification
              </span>
            </header>

            <div class="clinical-card-body sources-card-body">
              {#if sectionCitations.length > 0}
                <ul class="citation-list" aria-label="Classified clinical evidence references">
                  {#each sectionCitations as cite, cIdx (cIdx)}
                    <li class="citation-item citation-tier-{cite.tier}">
                      <div class="citation-badges-row">
                        <span class="citation-tier-badge tier-{cite.tier}">
                          {#if cite.tier === 'journal'}
                            <svg viewBox="0 0 16 16" fill="none" width="12" height="12" aria-hidden="true">
                              <path d="M3 2.75H11.5C12.33 2.75 13 3.42 13 4.25V13.25H4.5C3.67 13.25 3 12.58 3 11.75V2.75Z" stroke="currentColor" stroke-width="1.4" />
                              <path d="M5.5 5.75H10.5M5.5 8.25H9.25" stroke="currentColor" stroke-width="1.35" stroke-linecap="round" />
                            </svg>
                          {:else if cite.tier === 'guideline'}
                            <svg viewBox="0 0 16 16" fill="none" width="12" height="12" aria-hidden="true">
                              <path d="M8 1.75L13 3.75V7.6C13 10.7 10.86 13.35 8 14.1C5.14 13.35 3 10.7 3 7.6V3.75L8 1.75Z" stroke="currentColor" stroke-width="1.4" />
                              <path d="M5.8 8.1L7.25 9.55L10.35 6.45" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" />
                            </svg>
                          {:else}
                            <svg viewBox="0 0 16 16" fill="none" width="12" height="12" aria-hidden="true">
                              <path d="M8 2.25L14.25 13H1.75L8 2.25Z" stroke="currentColor" stroke-width="1.4" stroke-linejoin="round" />
                              <path d="M8 6.25V9.25" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" />
                              <circle cx="8" cy="11.15" r="0.75" fill="currentColor" />
                            </svg>
                          {/if}
                          <span>{cite.tierLabel}</span>
                        </span>

                        {#if cite.identifier}
                          <span class="citation-id-chip">{cite.identifier}</span>
                        {/if}
                      </div>

                      <div class="citation-text chat-markdown">{@html cite.html}</div>

                      {#if cite.tier === 'blocked_blog'}
                        <div class="citation-blocked-warning" role="note">
                          Non-Journal Warning: Blog or commercial health portals are NOT peer-reviewed clinical evidence. Verify with primary medical literature or your physician.
                        </div>
                      {/if}
                    </li>
                  {/each}
                </ul>
              {:else if section.html}
                <div class="chat-markdown">{@html section.html}</div>
              {:else}
                <p class="streaming-section-placeholder">Verifying peer-reviewed journals &amp; official guidelines…</p>
              {/if}

              <p class="sources-policy-note">
                Rujukan mengutamakan jurnal medis peer-reviewed dan pedoman klinis resmi — bukan blog.
              </p>
            </div>
          </section>
        {:else}
          <section class="m3-card clinical-card clinical-card-{section.kind}">
            <header class="clinical-card-header">
              <div class="clinical-card-title-row">
                <span class="clinical-step-pill">{section.numberLabel}</span>
                <div class="clinical-card-headings">
                  <h3 class="clinical-card-title">{section.title}</h3>
                  <p class="clinical-card-subtitle">{section.subtitle}</p>
                </div>
              </div>

              {#if section.kind === 'findings'}
                <span class="clinical-domain-tag tag-findings">Biomarkers &amp; Ranges</span>
              {:else if section.kind === 'actions'}
                <span class="clinical-domain-tag tag-actions">Tindakan Pertama</span>
              {:else if section.kind === 'doctor_prep'}
                <div class="prep-header-actions">
                  {#if section.checklistItems.length > 0}
                    <span class="clinical-domain-tag tag-prep">
                      {countCheckedForCard(messageId, section)} / {section.checklistItems.length} Checked
                    </span>
                  {/if}
                  <button
                    type="button"
                    class="m3-text-btn clarify-section-btn"
                    disabled={isStreaming}
                    onclick={() =>
                      handleChallenge(
                        'Please explain the rationale and peer-reviewed evidence behind these Doctor Preparation List questions, and note any alternative considerations I should discuss.'
                      )}
                  >
                    Clarify with AI
                  </button>
                </div>
              {/if}
            </header>

            <div class="clinical-card-body chat-markdown">
              {#if section.kind === 'doctor_prep' && section.checklistItems.length > 0}
                {#if section.preambleHtml}
                  <div class="prep-preamble">{@html section.preambleHtml}</div>
                {/if}

                <div class="prep-checklist" role="group" aria-label="Doctor visit questions checklist">
                  {#each section.checklistItems as item, qIdx (qIdx)}
                    {@const isChecked = Boolean(checkedPrepQuestions[questionKey(messageId, qIdx)])}
                    <div class="prep-check-row" class:is-checked={isChecked}>
                      <label class="prep-check-label">
                        <input
                          type="checkbox"
                          class="prep-checkbox-input"
                          checked={isChecked}
                          onchange={() => toggleQuestion(messageId, qIdx)}
                        />
                        <span class="prep-checkbox-visual" aria-hidden="true">
                          {#if isChecked}✓{/if}
                        </span>
                        <span class="prep-question-text">{@html item.html}</span>
                      </label>
                      <button
                        type="button"
                        class="clarify-item-btn"
                        disabled={isStreaming}
                        title="Ask AI to explain, justify, or challenge this point"
                        onclick={() =>
                          handleChallenge(
                            `Please clarify why this doctor question matters, what clinical evidence supports it, and any limitations: "${item.rawText}"`
                          )}
                      >
                        Clarify with AI
                      </button>
                    </div>
                  {/each}
                </div>

                {#if section.postambleHtml}
                  <div class="prep-postamble">{@html section.postambleHtml}</div>
                {/if}
              {:else if section.html}
                {@html section.html}
              {:else}
                <p class="streaming-section-placeholder">Preparing section details…</p>
              {/if}
            </div>
          </section>
        {/if}
      {/each}
    </div>

    {#if parsed.outroHtml}
      <div class="assistant-outro chat-markdown">
        {@html parsed.outroHtml}
      </div>
    {/if}
  {:else}
    <div class="m3-card freeform-response-card chat-markdown">
      {@html parsed.fallbackHtml}
    </div>
  {/if}
{/snippet}

{#snippet postResponseDisclaimer()}
  <aside class="post-response-disclaimer" aria-label="Medical disclaimer">
    <div class="disclaimer-icon-wrap" aria-hidden="true">
      <svg viewBox="0 0 20 20" fill="none" width="16" height="16">
        <path
          d="M10 2.25L18 16.5H2L10 2.25Z"
          stroke="currentColor"
          stroke-width="1.6"
          stroke-linejoin="round"
        />
        <path d="M10 7.5V11.25" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" />
        <circle cx="10" cy="14" r="0.95" fill="currentColor" />
      </svg>
    </div>
    <div class="disclaimer-copy">
      <strong>Educational &amp; Consultation-Preparation Only — Not a Medical Diagnosis:</strong>
      This output does not constitute medical advice, diagnosis, or prescription. Verify all
      <em>Initial Actions (Tindakan Pertama)</em>, XAI reasoning, and lab interpretations with a
      licensed physician, and seek immediate emergency care for urgent symptoms.
    </div>
    <button type="button" class="disclaimer-terms-btn" onclick={onOpenTerms}>
      Terms &amp; Privacy
    </button>
  </aside>
{/snippet}

<div class="chat-view">
  {#if conversation && hasMessages}
    <header class="conversation-topbar">
      <div class="topbar-meta">
        <h2 class="topbar-title" title={conversation.title}>
          {conversation.title || 'Health Consultation'}
        </h2>
        <div class="topbar-badges">
          <span class="m3-meta-chip">
            {conversation.messages.length}
            {conversation.messages.length === 1 ? 'message' : 'messages'}
          </span>
          {#if conversation.documents.length > 0}
            <span class="m3-meta-chip m3-meta-chip-primary">
              {conversation.documents.length}
              {conversation.documents.length === 1 ? 'lab doc' : 'lab docs'} attached
            </span>
          {/if}
        </div>
      </div>

      <div class="topbar-actions" role="group" aria-label="Export Doctor Visit Brief">
        <button
          type="button"
          class="m3-outlined-btn"
          onclick={onExportBrief}
          disabled={isStreaming}
          title="Open Doctor Visit Brief (.md / PDF)"
        >
          <svg viewBox="0 0 20 20" fill="none" width="15" height="15" aria-hidden="true">
            <path
              d="M10 3.25V12.5M10 12.5L6.5 9M10 12.5L13.5 9M4 15.75H16"
              stroke="currentColor"
              stroke-width="1.7"
              stroke-linecap="round"
              stroke-linejoin="round"
            />
          </svg>
          <span>Export Brief (.md / PDF)</span>
        </button>

        <button
          type="button"
          class="m3-filled-btn"
          onclick={handlePrintPdf}
          disabled={isStreaming}
          title="Quick Print / Save Doctor Visit Brief as PDF"
        >
          <svg viewBox="0 0 20 20" fill="none" width="15" height="15" aria-hidden="true">
            <path
              d="M6 6.5V3.5H14V6.5M6 14H4.5C3.67 14 3 13.33 3 12.5V8.5C3 7.67 3.67 7 4.5 7H15.5C16.33 7 17 7.67 17 8.5V12.5C17 13.33 16.33 14 15.5 14H14M6 11.5H14V16.5H6V11.5Z"
              stroke="currentColor"
              stroke-width="1.6"
              stroke-linejoin="round"
            />
          </svg>
          <span>Print PDF</span>
        </button>
      </div>
    </header>
  {/if}

  <div class="chat-scroll-area" bind:this={scrollContainer}>
    {#if showWelcome}
      <div class="welcome-hero">
        <div class="hero-kicker-row">
          <div class="hero-kicker">
            <span class="hero-shield-dot" aria-hidden="true"></span>
            <span>Local-First Encrypted Health Q&amp;A &amp; Lab Analyzer</span>
          </div>
          <span class="hero-evidence-chip">
            XAI • Peer-Reviewed Journals &amp; Official Guidelines (No Blogs)
          </span>
        </div>

        <h1 class="hero-headline">
          Decode lab results clearly &amp; prepare evidence-backed questions for your doctor
        </h1>
        <p class="hero-lead">
          Upload a lab report (<code>.pdf</code>, scanned <code>.png</code>/<code>.jpg</code>, or
          <code>.docx</code>) or describe your health question. Records stay encrypted on-device with
          <strong>AES-256-GCM</strong> and PII/PHI scrubbing before reaching
          <strong>{formatProviderName(activeProvider)}</strong>.
        </p>

        <div class="privacy-pillars" aria-label="Local privacy and XAI safeguards">
          <div class="pillar-card">
            <div class="pillar-icon pillar-primary" aria-hidden="true">
              <svg viewBox="0 0 20 20" fill="none" width="17" height="17">
                <rect
                  x="4.25"
                  y="8.5"
                  width="11.5"
                  height="8.25"
                  rx="2"
                  stroke="currentColor"
                  stroke-width="1.6"
                />
                <path
                  d="M6.75 8.5V6.25C6.75 4.455 8.205 3 10 3C11.795 3 13.25 4.455 13.25 6.25V8.5"
                  stroke="currentColor"
                  stroke-width="1.6"
                />
              </svg>
            </div>
            <div>
              <div class="pillar-title">Local-First Privacy</div>
              <div class="pillar-desc">Encrypted SQLite, offline OCR &amp; human-in-the-loop PII redaction.</div>
            </div>
          </div>

          <div class="pillar-card">
            <div class="pillar-icon pillar-secondary" aria-hidden="true">
              <svg viewBox="0 0 20 20" fill="none" width="17" height="17">
                <path
                  d="M10 2.5L16.25 5V9.75C16.25 13.65 13.58 16.95 10 17.85C6.42 16.95 3.75 13.65 3.75 9.75V5L10 2.5Z"
                  stroke="currentColor"
                  stroke-width="1.6"
                />
                <path
                  d="M7.5 10.1L9.2 11.8L12.75 8.25"
                  stroke="currentColor"
                  stroke-width="1.7"
                  stroke-linecap="round"
                  stroke-linejoin="round"
                />
              </svg>
            </div>
            <div>
              <div class="pillar-title">Peer-Reviewed Evidence</div>
              <div class="pillar-desc">Verifies medical journals (DOI/PMID) &amp; guidelines; flags blogs.</div>
            </div>
          </div>

          <div class="pillar-card">
            <div class="pillar-icon pillar-tertiary" aria-hidden="true">
              <svg viewBox="0 0 20 20" fill="none" width="17" height="17">
                <circle cx="10" cy="10" r="7.25" stroke="currentColor" stroke-width="1.6" />
                <path d="M10 6.5V10.25L12.5 11.75" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" />
              </svg>
            </div>
            <div>
              <div class="pillar-title">Explainable AI (XAI)</div>
              <div class="pillar-desc">Shows biomarker triggers, uncertainty &amp; lets you challenge any point.</div>
            </div>
          </div>
        </div>

        <div class="starter-section">
          <div class="starter-heading">Try a structured clinical preparation prompt</div>
          <div class="starter-grid">
            {#each STARTER_PROMPTS as item (item.prompt)}
              <button
                type="button"
                class="starter-tonal-card"
                onclick={() => onQuickPrompt(item.prompt)}
              >
                <span class="starter-badge">{item.badge}</span>
                <span class="starter-prompt-text">“{item.prompt}”</span>
                <span class="starter-hint">{item.hint}</span>
              </button>
            {/each}
          </div>
        </div>
      </div>
    {:else}
      <div class="thread-container">
        {#if conversation}
          {#each conversation.messages as msg, mIdx (msg.id)}
            {#if msg.role === 'user'}
              {@const attachedDocs = resolveAttachments(msg)}
              <article class="message-row message-row-user">
                <div class="user-bubble">
                  {#if attachedDocs.length > 0 || (msg.attachmentIds && msg.attachmentIds.length > 0)}
                    <div class="user-attachments" aria-label="Attached lab documents">
                      {#if attachedDocs.length > 0}
                        {#each attachedDocs as doc (doc.id)}
                          {@const piiCount = countRedactions(doc)}
                          <div class="user-doc-badge">
                            <span class="doc-ext-pill">{formatDocBadgeType(doc)}</span>
                            <span class="doc-badge-name" title={doc.filename}>{doc.filename}</span>
                            {#if piiCount > 0}
                              <span class="doc-pii-tag">{piiCount} PII masked</span>
                            {/if}
                          </div>
                        {/each}
                      {:else}
                        {#each msg.attachmentIds as fallbackId (fallbackId)}
                          <div class="user-doc-badge">
                            <span class="doc-ext-pill">LAB DOC</span>
                            <span class="doc-badge-name">Attached document</span>
                          </div>
                        {/each}
                      {/if}
                    </div>
                  {/if}

                  <div class="user-message-text">{msg.content}</div>
                  {#if msg.createdAt}
                    <div class="user-timestamp">{formatTimestamp(msg.createdAt)}</div>
                  {/if}
                </div>
              </article>
            {:else}
              {@const parsed = parseStructuredHealthSections(msg.content)}
              {@const docCount = getProvenanceDocCount(mIdx)}
              <article class="message-row message-row-assistant">
                {@render hcaiTrustHeader(parsed, msg.provider, docCount, msg.createdAt, false)}

                <div class="assistant-content-wrap">
                  {@render clinicalResponseCards(parsed, msg.id)}
                  {@render postResponseDisclaimer()}
                </div>
              </article>
            {/if}
          {/each}
        {/if}

        {#if isStreaming}
          {@const streamDocCount = getProvenanceDocCount(null)}
          <article class="message-row message-row-assistant is-streaming" aria-live="polite">
            {@render hcaiTrustHeader(parsedStreaming, activeProvider, streamDocCount, null, true)}

            <div class="assistant-content-wrap">
              {#if streamingText.trim().length > 0}
                {@render clinicalResponseCards(parsedStreaming, 'streaming-live')}
                {@render postResponseDisclaimer()}
              {:else}
                <div class="streaming-skeleton-card">
                  <div class="skeleton-line skeleton-w45"></div>
                  <div class="skeleton-line skeleton-w85"></div>
                  <div class="skeleton-line skeleton-w70"></div>
                  <p class="skeleton-caption">
                    Organizing <strong>1. Key Findings</strong>, <strong>2. Tindakan Pertama</strong>,
                    <strong>3. Doctor Prep</strong>, <strong>4. XAI Reasoning</strong>, and
                    <strong>5. Peer-Reviewed Clinical Sources</strong>…
                  </p>
                </div>
              {/if}
            </div>
          </article>
        {/if}
      </div>
    {/if}
  </div>
</div>

<style>
  .chat-view {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    overflow: hidden;
    background: var(--md-sys-color-surface, #f4fbfa);
    color: var(--md-sys-color-on-surface, #161d1d);
  }

  /* M3 Top App Bar (Conversation Context) */
  .conversation-topbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 12px 24px;
    background: var(--md-sys-color-surface-container-low, #eff5f4);
    border-bottom: 1px solid var(--md-sys-color-outline-variant, #bec9c8);
    flex-shrink: 0;
  }

  .topbar-meta {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
  }

  .topbar-title {
    margin: 0;
    font-size: 1rem;
    font-weight: 600;
    color: var(--md-sys-color-on-surface, #161d1d);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    max-width: 380px;
    letter-spacing: -0.01em;
  }

  .topbar-badges {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-shrink: 0;
  }

  .m3-meta-chip {
    font-size: 0.74rem;
    font-weight: 600;
    padding: 3px 10px;
    border-radius: var(--md-sys-shape-corner-small, 8px);
    background: var(--md-sys-color-surface-container-high, #e3e9e8);
    color: var(--md-sys-color-on-surface-variant, #3f4948);
  }

  .m3-meta-chip-primary {
    background: var(--md-sys-color-primary-container, #9cf1f0);
    color: var(--md-sys-color-on-primary-container, #002020);
  }

  .topbar-actions {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-shrink: 0;
  }

  .m3-outlined-btn,
  .m3-filled-btn,
  .m3-tonal-btn,
  .m3-text-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    border-radius: var(--md-sys-shape-corner-full, 9999px);
    font-size: 0.8rem;
    font-weight: 600;
    padding: 7px 14px;
    transition: background 0.16s ease, border-color 0.16s ease, box-shadow 0.16s ease;
  }

  .m3-outlined-btn {
    background: transparent;
    color: var(--md-sys-color-primary, #006a6a);
    border: 1px solid var(--md-sys-color-outline, #6f7979);
  }

  .m3-outlined-btn:hover:not(:disabled) {
    background: color-mix(in srgb, var(--md-sys-color-primary, #006a6a) 8%, transparent);
  }

  .m3-filled-btn {
    background: var(--md-sys-color-primary, #006a6a);
    color: var(--md-sys-color-on-primary, #ffffff);
    border: 1px solid transparent;
  }

  .m3-filled-btn:hover:not(:disabled) {
    box-shadow: 0 1px 3px rgba(0, 0, 0, 0.18);
    filter: brightness(1.06);
  }

  .m3-tonal-btn {
    background: var(--md-sys-color-secondary-container, #cce8e7);
    color: var(--md-sys-color-on-secondary-container, #051f1f);
    border: 1px solid transparent;
    padding: 6px 12px;
    font-size: 0.77rem;
  }

  .m3-tonal-btn:hover:not(:disabled) {
    filter: brightness(0.96);
  }

  .m3-text-btn {
    background: transparent;
    color: var(--md-sys-color-primary, #006a6a);
    border: 0;
    padding: 5px 10px;
    font-size: 0.77rem;
  }

  .m3-text-btn:hover:not(:disabled) {
    background: color-mix(in srgb, var(--md-sys-color-primary, #006a6a) 10%, transparent);
  }

  .m3-outlined-btn:disabled,
  .m3-filled-btn:disabled,
  .m3-tonal-btn:disabled,
  .m3-text-btn:disabled {
    opacity: 0.45;
  }

  /* Scrollable Thread Area */
  .chat-scroll-area {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 24px 24px 32px;
  }

  /* M3 Welcome Hero */
  .welcome-hero {
    max-width: 860px;
    margin: 8px auto 0;
    padding: 28px 32px;
    background: var(--md-sys-color-surface-container-low, #eff5f4);
    border: 1px solid var(--md-sys-color-outline-variant, #bec9c8);
    border-radius: var(--md-sys-shape-corner-extra-large, 24px);
  }

  .hero-kicker-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }

  .hero-kicker {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    padding: 5px 13px;
    border-radius: var(--md-sys-shape-corner-full, 9999px);
    background: var(--md-sys-color-primary-container, #9cf1f0);
    color: var(--md-sys-color-on-primary-container, #002020);
    font-size: 0.77rem;
    font-weight: 700;
  }

  .hero-evidence-chip {
    display: inline-flex;
    align-items: center;
    padding: 5px 12px;
    border-radius: var(--md-sys-shape-corner-full, 9999px);
    background: var(--md-sys-color-tertiary-container, #cfe5ff);
    color: var(--md-sys-color-on-tertiary-container, #001d35);
    font-size: 0.75rem;
    font-weight: 600;
  }

  .hero-shield-dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--md-sys-color-primary, #006a6a);
  }

  .hero-headline {
    margin: 16px 0 10px;
    font-size: 1.62rem;
    line-height: 1.25;
    font-weight: 700;
    letter-spacing: -0.02em;
    color: var(--md-sys-color-on-surface, #161d1d);
  }

  .hero-lead {
    margin: 0 0 22px;
    color: var(--md-sys-color-on-surface-variant, #3f4948);
    font-size: 0.94rem;
    line-height: 1.6;
  }

  .hero-lead code {
    padding: 1px 6px;
    border-radius: 6px;
    background: var(--md-sys-color-surface-container-highest, #dde4e3);
    font-size: 0.84rem;
    color: var(--md-sys-color-on-surface, #161d1d);
  }

  .privacy-pillars {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 12px;
    margin-bottom: 24px;
  }

  .pillar-card {
    display: flex;
    align-items: flex-start;
    gap: 11px;
    padding: 14px;
    border-radius: var(--md-sys-shape-corner-large, 16px);
    background: var(--md-sys-color-surface-container-lowest, #ffffff);
    border: 1px solid var(--md-sys-color-outline-variant, #bec9c8);
  }

  .pillar-icon {
    width: 34px;
    height: 34px;
    border-radius: 10px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }

  .pillar-primary {
    background: var(--md-sys-color-primary-container, #9cf1f0);
    color: var(--md-sys-color-on-primary-container, #002020);
  }

  .pillar-secondary {
    background: var(--md-sys-color-secondary-container, #cce8e7);
    color: var(--md-sys-color-on-secondary-container, #051f1f);
  }

  .pillar-tertiary {
    background: var(--md-sys-color-tertiary-container, #cfe5ff);
    color: var(--md-sys-color-on-tertiary-container, #001d35);
  }

  .pillar-title {
    font-size: 0.84rem;
    font-weight: 700;
    color: var(--md-sys-color-on-surface, #161d1d);
    margin-bottom: 2px;
  }

  .pillar-desc {
    font-size: 0.76rem;
    line-height: 1.44;
    color: var(--md-sys-color-on-surface-variant, #3f4948);
  }

  .starter-heading {
    font-size: 0.76rem;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--md-sys-color-on-surface-variant, #3f4948);
    margin-bottom: 10px;
  }

  .starter-grid {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 12px;
  }

  .starter-tonal-card {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    text-align: left;
    gap: 8px;
    padding: 16px;
    border-radius: var(--md-sys-shape-corner-large, 16px);
    background: var(--md-sys-color-secondary-container, #cce8e7);
    color: var(--md-sys-color-on-secondary-container, #051f1f);
    border: 1px solid transparent;
    transition: transform 0.14s ease, box-shadow 0.14s ease, border-color 0.14s ease;
  }

  .starter-tonal-card:hover {
    transform: translateY(-1px);
    border-color: var(--md-sys-color-primary, #006a6a);
    box-shadow: 0 3px 10px rgba(0, 106, 106, 0.12);
  }

  .starter-badge {
    font-size: 0.7rem;
    font-weight: 700;
    padding: 2px 9px;
    border-radius: var(--md-sys-shape-corner-full, 9999px);
    background: var(--md-sys-color-surface-container-lowest, #ffffff);
    color: var(--md-sys-color-primary, #006a6a);
  }

  .starter-prompt-text {
    font-size: 0.87rem;
    font-weight: 650;
    line-height: 1.38;
    color: var(--md-sys-color-on-surface, #161d1d);
  }

  .starter-hint {
    font-size: 0.75rem;
    line-height: 1.42;
    color: var(--md-sys-color-on-surface-variant, #3f4948);
  }

  /* Thread Layout */
  .thread-container {
    max-width: 900px;
    margin: 0 auto;
    display: flex;
    flex-direction: column;
    gap: 24px;
  }

  .message-row {
    display: flex;
    flex-direction: column;
  }

  .message-row-user {
    align-items: flex-end;
  }

  .user-bubble {
    max-width: min(76%, 640px);
    padding: 13px 18px;
    border-radius: 20px 20px 6px 20px;
    background: var(--md-sys-color-primary, #006a6a);
    color: var(--md-sys-color-on-primary, #ffffff);
    box-shadow: 0 1px 3px rgba(0, 0, 0, 0.08);
  }

  .user-attachments {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin-bottom: 9px;
  }

  .user-doc-badge {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 3px 9px;
    border-radius: var(--md-sys-shape-corner-small, 8px);
    background: rgba(255, 255, 255, 0.16);
    font-size: 0.74rem;
  }

  .doc-ext-pill {
    font-size: 0.66rem;
    font-weight: 800;
    padding: 1px 5px;
    border-radius: 4px;
    background: rgba(255, 255, 255, 0.24);
  }

  .doc-badge-name {
    max-width: 180px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-weight: 600;
  }

  .doc-pii-tag {
    font-size: 0.68rem;
    padding: 1px 6px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.22);
    font-weight: 600;
  }

  .user-message-text {
    white-space: pre-wrap;
    word-break: break-word;
    font-size: 0.93rem;
    line-height: 1.52;
  }

  .user-timestamp {
    margin-top: 6px;
    font-size: 0.7rem;
    opacity: 0.8;
    text-align: right;
  }

  /* Per-Response HCAI Trust Calibration Header */
  .message-row-assistant {
    gap: 10px;
  }

  .hcai-trust-header {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
  }

  .hcai-identity {
    display: inline-flex;
    align-items: center;
    gap: 9px;
  }

  .assistant-avatar {
    width: 28px;
    height: 28px;
    border-radius: 10px;
    background: var(--md-sys-color-primary-container, #9cf1f0);
    color: var(--md-sys-color-on-primary-container, #002020);
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }

  .pulse-avatar {
    animation: pulse 1.6s ease-in-out infinite;
  }

  .assistant-label {
    font-size: 0.84rem;
    font-weight: 700;
    color: var(--md-sys-color-on-surface, #161d1d);
  }

  .assistant-time {
    font-size: 0.74rem;
    color: var(--md-sys-color-on-surface-variant, #3f4948);
  }

  .hcai-chips-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 7px;
  }

  .m3-assist-chip {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 4px 10px;
    border-radius: var(--md-sys-shape-corner-small, 8px);
    font-size: 0.74rem;
    font-weight: 600;
    border: 1px solid var(--md-sys-color-outline-variant, #bec9c8);
    background: var(--md-sys-color-surface-container-lowest, #ffffff);
    color: var(--md-sys-color-on-surface-variant, #3f4948);
  }

  .chip-provider {
    background: var(--md-sys-color-surface-container-high, #e3e9e8);
    border-color: transparent;
    color: var(--md-sys-color-on-surface, #161d1d);
  }

  .chip-provenance-doc {
    background: var(--md-sys-color-secondary-container, #cce8e7);
    border-color: transparent;
    color: var(--md-sys-color-on-secondary-container, #051f1f);
  }

  .chip-evidence-verified {
    background: var(--md-sys-color-tertiary-container, #cfe5ff);
    border-color: transparent;
    color: var(--md-sys-color-on-tertiary-container, #001d35);
  }

  .chip-evidence-missing {
    background: var(--md-sys-color-warning-container, #fef3c7);
    border-color: #f59e0b;
    color: var(--md-sys-color-on-warning-container, #78350f);
  }

  .chip-evidence-blocked {
    background: var(--md-sys-color-error-container, #ffdad6);
    border-color: transparent;
    color: var(--md-sys-color-on-error-container, #410002);
  }

  .chip-streaming {
    background: var(--md-sys-color-primary-container, #9cf1f0);
    border-color: transparent;
    color: var(--md-sys-color-on-primary-container, #002020);
  }

  .streaming-dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--md-sys-color-primary, #006a6a);
    animation: pulse 1.1s ease-in-out infinite;
  }

  .assistant-content-wrap {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  /* 5 M3 Structured Clinical Cards */
  .clinical-cards-stack {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .m3-card {
    border-radius: var(--md-sys-shape-corner-large, 16px);
    border: 1px solid var(--md-sys-color-outline-variant, #bec9c8);
    background: var(--md-sys-color-surface-container-lowest, #ffffff);
    overflow: hidden;
  }

  .clinical-card-findings {
    background: var(--md-sys-color-surface-container-lowest, #ffffff);
  }

  .clinical-card-actions {
    background: var(--md-sys-color-surface-container-low, #eff5f4);
  }

  .clinical-card-doctor_prep {
    background: var(--md-sys-color-surface-container-lowest, #ffffff);
  }

  .clinical-card-xai_reasoning {
    background: var(--md-sys-color-surface-container, #e9efee);
    border-color: var(--md-sys-color-outline-variant, #bec9c8);
  }

  .clinical-card-clinical_sources {
    background: color-mix(in srgb, var(--md-sys-color-tertiary-container, #cfe5ff) 28%, var(--md-sys-color-surface-container-lowest, #ffffff));
    border-color: color-mix(in srgb, var(--md-sys-color-primary, #006a6a) 28%, var(--md-sys-color-outline-variant, #bec9c8));
  }

  .clinical-card-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 13px 18px;
    border-bottom: 1px solid var(--md-sys-color-outline-variant, #bec9c8);
    background: color-mix(in srgb, var(--md-sys-color-surface-container-low, #eff5f4) 65%, transparent);
    flex-wrap: wrap;
  }

  .clinical-card-title-row {
    display: flex;
    align-items: center;
    gap: 12px;
    min-width: 0;
  }

  .clinical-step-pill {
    width: 30px;
    height: 30px;
    border-radius: 10px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    font-size: 0.78rem;
    font-weight: 800;
    flex-shrink: 0;
    background: var(--md-sys-color-primary-container, #9cf1f0);
    color: var(--md-sys-color-on-primary-container, #002020);
  }

  .clinical-card-actions .clinical-step-pill {
    background: var(--md-sys-color-warning-container, #fef3c7);
    color: var(--md-sys-color-on-warning-container, #78350f);
  }

  .clinical-card-doctor_prep .clinical-step-pill {
    background: var(--md-sys-color-secondary-container, #cce8e7);
    color: var(--md-sys-color-on-secondary-container, #051f1f);
  }

  .clinical-card-xai_reasoning .clinical-step-pill {
    background: var(--md-sys-color-surface-container-highest, #dde4e3);
    color: var(--md-sys-color-on-surface, #161d1d);
  }

  .clinical-card-clinical_sources .clinical-step-pill {
    background: var(--md-sys-color-tertiary-container, #cfe5ff);
    color: var(--md-sys-color-on-tertiary-container, #001d35);
  }

  .clinical-card-headings {
    min-width: 0;
  }

  .clinical-card-title {
    margin: 0;
    font-size: 0.96rem;
    font-weight: 700;
    color: var(--md-sys-color-on-surface, #161d1d);
    line-height: 1.25;
  }

  .clinical-card-subtitle {
    margin: 2px 0 0;
    font-size: 0.77rem;
    color: var(--md-sys-color-on-surface-variant, #3f4948);
  }

  .clinical-domain-tag {
    font-size: 0.72rem;
    font-weight: 700;
    padding: 4px 10px;
    border-radius: var(--md-sys-shape-corner-full, 9999px);
    flex-shrink: 0;
  }

  .tag-findings {
    background: var(--md-sys-color-primary-container, #9cf1f0);
    color: var(--md-sys-color-on-primary-container, #002020);
  }

  .tag-actions {
    background: var(--md-sys-color-warning-container, #fef3c7);
    color: var(--md-sys-color-on-warning-container, #78350f);
  }

  .tag-prep {
    background: var(--md-sys-color-secondary-container, #cce8e7);
    color: var(--md-sys-color-on-secondary-container, #051f1f);
  }

  .tag-sources {
    background: var(--md-sys-color-tertiary-container, #cfe5ff);
    color: var(--md-sys-color-on-tertiary-container, #001d35);
  }

  .clinical-card-body {
    padding: 16px 18px;
  }

  /* Doctor Prep Checklist + HCAI Clarify Button */
  .prep-header-actions {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .prep-checklist {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin: 6px 0;
  }

  .prep-check-row {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 10px;
    padding: 10px 12px;
    border-radius: var(--md-sys-shape-corner-medium, 12px);
    background: var(--md-sys-color-surface-container-low, #eff5f4);
    border: 1px solid transparent;
    transition: background 0.14s ease, border-color 0.14s ease;
  }

  .prep-check-row:hover {
    border-color: var(--md-sys-color-outline-variant, #bec9c8);
  }

  .prep-check-row.is-checked {
    background: color-mix(in srgb, var(--md-sys-color-primary-container, #9cf1f0) 35%, transparent);
  }

  .prep-check-label {
    display: flex;
    align-items: flex-start;
    gap: 10px;
    cursor: pointer;
    flex: 1;
    min-width: 0;
  }

  .prep-checkbox-input {
    position: absolute;
    opacity: 0;
    pointer-events: none;
  }

  .prep-checkbox-visual {
    width: 19px;
    height: 19px;
    margin-top: 2px;
    border-radius: 5px;
    border: 2px solid var(--md-sys-color-outline, #6f7979);
    background: var(--md-sys-color-surface-container-lowest, #ffffff);
    color: var(--md-sys-color-on-primary, #ffffff);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    font-size: 0.74rem;
    font-weight: 800;
    flex-shrink: 0;
    transition: background 0.14s ease, border-color 0.14s ease;
  }

  .prep-check-row.is-checked .prep-checkbox-visual {
    background: var(--md-sys-color-primary, #006a6a);
    border-color: var(--md-sys-color-primary, #006a6a);
  }

  .prep-question-text {
    font-size: 0.9rem;
    line-height: 1.5;
    color: var(--md-sys-color-on-surface, #161d1d);
  }

  .prep-check-row.is-checked .prep-question-text {
    text-decoration: line-through;
    opacity: 0.7;
  }

  .clarify-item-btn {
    flex-shrink: 0;
    padding: 4px 10px;
    border-radius: var(--md-sys-shape-corner-full, 9999px);
    border: 1px solid var(--md-sys-color-outline-variant, #bec9c8);
    background: var(--md-sys-color-surface-container-lowest, #ffffff);
    color: var(--md-sys-color-primary, #006a6a);
    font-size: 0.72rem;
    font-weight: 600;
    white-space: nowrap;
    transition: background 0.14s ease, border-color 0.14s ease;
  }

  .clarify-item-btn:hover:not(:disabled) {
    background: var(--md-sys-color-primary-container, #9cf1f0);
    border-color: var(--md-sys-color-primary, #006a6a);
    color: var(--md-sys-color-on-primary-container, #002020);
  }

  /* Card 4: XAI Reasoning & Uncertainty */
  .xai-title-badge-row {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  .xai-kicker-chip {
    font-size: 0.7rem;
    font-weight: 700;
    padding: 2px 8px;
    border-radius: var(--md-sys-shape-corner-full, 9999px);
    background: var(--md-sys-color-surface-container-lowest, #ffffff);
    color: var(--md-sys-color-primary, #006a6a);
    border: 1px solid var(--md-sys-color-outline-variant, #bec9c8);
  }

  .xai-chevron {
    transition: transform 0.18s ease;
  }

  .xai-chevron.is-rotated {
    transform: rotate(180deg);
  }

  .xai-calibration-strip {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin-bottom: 12px;
  }

  .xai-pillar-pill {
    font-size: 0.71rem;
    font-weight: 600;
    padding: 3px 9px;
    border-radius: var(--md-sys-shape-corner-small, 8px);
    background: var(--md-sys-color-surface-container-lowest, #ffffff);
    color: var(--md-sys-color-on-surface-variant, #3f4948);
    border: 1px solid var(--md-sys-color-outline-variant, #bec9c8);
  }

  /* Card 5: Clinical Evidence & Peer-Reviewed Sources */
  .citation-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .citation-item {
    padding: 12px 14px;
    border-radius: var(--md-sys-shape-corner-medium, 12px);
    background: var(--md-sys-color-surface-container-lowest, #ffffff);
    border: 1px solid var(--md-sys-color-outline-variant, #bec9c8);
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .citation-tier-blocked_blog {
    background: color-mix(in srgb, var(--md-sys-color-error-container, #ffdad6) 45%, #ffffff);
    border-color: var(--md-sys-color-error, #ba1a1a);
  }

  .citation-tier-unverified {
    background: color-mix(in srgb, var(--md-sys-color-warning-container, #fef3c7) 45%, #ffffff);
    border-color: #d97706;
  }

  .citation-badges-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 7px;
  }

  .citation-tier-badge {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 3px 9px;
    border-radius: var(--md-sys-shape-corner-full, 9999px);
    font-size: 0.72rem;
    font-weight: 700;
  }

  .tier-journal {
    background: var(--md-sys-color-primary-container, #9cf1f0);
    color: var(--md-sys-color-on-primary-container, #002020);
  }

  .tier-guideline {
    background: var(--md-sys-color-tertiary-container, #cfe5ff);
    color: var(--md-sys-color-on-tertiary-container, #001d35);
  }

  .tier-unverified {
    background: var(--md-sys-color-warning-container, #fef3c7);
    color: var(--md-sys-color-on-warning-container, #78350f);
  }

  .tier-blocked_blog {
    background: var(--md-sys-color-error-container, #ffdad6);
    color: var(--md-sys-color-on-error-container, #410002);
  }

  .citation-id-chip {
    font-family: var(--font-mono, ui-monospace, SFMono-Regular, Menlo, monospace);
    font-size: 0.71rem;
    font-weight: 600;
    padding: 2px 8px;
    border-radius: 6px;
    background: var(--md-sys-color-surface-container-high, #e3e9e8);
    color: var(--md-sys-color-on-surface-variant, #3f4948);
  }

  .citation-text {
    font-size: 0.87rem;
    line-height: 1.5;
    color: var(--md-sys-color-on-surface, #161d1d);
  }

  .citation-blocked-warning {
    margin-top: 2px;
    padding: 7px 10px;
    border-radius: var(--md-sys-shape-corner-small, 8px);
    background: var(--md-sys-color-error-container, #ffdad6);
    color: var(--md-sys-color-on-error-container, #410002);
    font-size: 0.76rem;
    font-weight: 600;
  }

  .sources-policy-note {
    margin: 12px 0 0;
    padding-top: 10px;
    border-top: 1px dashed var(--md-sys-color-outline-variant, #bec9c8);
    font-size: 0.78rem;
    font-style: italic;
    color: var(--md-sys-color-on-surface-variant, #3f4948);
  }

  /* Freeform & Streaming */
  .freeform-response-card {
    padding: 16px 20px;
  }

  .assistant-intro,
  .assistant-outro {
    padding: 0 4px;
    font-size: 0.92rem;
    color: var(--md-sys-color-on-surface-variant, #3f4948);
  }

  .streaming-section-placeholder {
    margin: 0;
    font-size: 0.86rem;
    color: var(--md-sys-color-on-surface-variant, #3f4948);
    font-style: italic;
  }

  .streaming-skeleton-card {
    padding: 18px 20px;
    border-radius: var(--md-sys-shape-corner-large, 16px);
    background: var(--md-sys-color-surface-container-lowest, #ffffff);
    border: 1px solid var(--md-sys-color-outline-variant, #bec9c8);
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .skeleton-line {
    height: 11px;
    border-radius: 6px;
    background: linear-gradient(
      90deg,
      var(--md-sys-color-surface-container-high, #e3e9e8) 25%,
      var(--md-sys-color-surface-container-low, #eff5f4) 50%,
      var(--md-sys-color-surface-container-high, #e3e9e8) 75%
    );
    background-size: 200% 100%;
    animation: shimmer 1.4s infinite linear;
  }

  .skeleton-w45 { width: 45%; }
  .skeleton-w85 { width: 85%; }
  .skeleton-w70 { width: 70%; }

  .skeleton-caption {
    margin: 4px 0 0;
    font-size: 0.8rem;
    color: var(--md-sys-color-on-surface-variant, #3f4948);
  }

  /* Mandatory Post-Response M3 Medical Disclaimer Strip */
  .post-response-disclaimer {
    display: flex;
    align-items: center;
    gap: 11px;
    padding: 10px 14px;
    border-radius: var(--md-sys-shape-corner-medium, 12px);
    background: var(--md-sys-color-warning-container, #fef3c7);
    color: var(--md-sys-color-on-warning-container, #78350f);
    font-size: 0.77rem;
    line-height: 1.45;
  }

  .disclaimer-icon-wrap {
    flex-shrink: 0;
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }

  .disclaimer-copy {
    flex: 1;
  }

  .disclaimer-terms-btn {
    flex-shrink: 0;
    padding: 5px 11px;
    border-radius: var(--md-sys-shape-corner-full, 9999px);
    border: 1px solid color-mix(in srgb, var(--md-sys-color-on-warning-container, #78350f) 30%, transparent);
    background: rgba(255, 255, 255, 0.7);
    color: var(--md-sys-color-on-warning-container, #78350f);
    font-size: 0.73rem;
    font-weight: 700;
    white-space: nowrap;
  }

  .disclaimer-terms-btn:hover {
    background: #ffffff;
  }

  /* Scoped Global Markdown Styling inside Clinical Cards */
  .chat-markdown :global(.md-p) {
    margin: 0 0 9px;
    line-height: 1.58;
  }

  .chat-markdown :global(.md-p:last-child) {
    margin-bottom: 0;
  }

  .chat-markdown :global(.md-h1),
  .chat-markdown :global(.md-h2),
  .chat-markdown :global(.md-h3),
  .chat-markdown :global(.md-h4) {
    margin: 12px 0 6px;
    color: var(--md-sys-color-on-surface, #161d1d);
    font-weight: 700;
  }

  .chat-markdown :global(.md-ul),
  .chat-markdown :global(.md-ol) {
    margin: 6px 0 10px 20px;
    padding: 0;
  }

  .chat-markdown :global(.md-li) {
    margin-bottom: 5px;
    line-height: 1.52;
  }

  .chat-markdown :global(.md-li-urgent) {
    color: var(--md-sys-color-error, #ba1a1a);
    font-weight: 600;
  }

  .chat-markdown :global(.md-table-wrap) {
    margin: 10px 0;
    overflow-x: auto;
    border-radius: var(--md-sys-shape-corner-medium, 12px);
    border: 1px solid var(--md-sys-color-outline-variant, #bec9c8);
  }

  .chat-markdown :global(.md-table) {
    width: 100%;
    border-collapse: collapse;
    font-size: 0.85rem;
  }

  .chat-markdown :global(.md-table th) {
    background: var(--md-sys-color-surface-container-high, #e3e9e8);
    color: var(--md-sys-color-on-surface, #161d1d);
    font-weight: 700;
    padding: 9px 12px;
    border-bottom: 1px solid var(--md-sys-color-outline-variant, #bec9c8);
  }

  .chat-markdown :global(.md-table td) {
    padding: 9px 12px;
    border-bottom: 1px solid color-mix(in srgb, var(--md-sys-color-outline-variant, #bec9c8) 60%, transparent);
    vertical-align: top;
  }

  .chat-markdown :global(.md-table tbody tr:last-child td) {
    border-bottom: none;
  }

  .chat-markdown :global(.md-tr-abnormal td) {
    background: color-mix(in srgb, var(--md-sys-color-warning-container, #fef3c7) 42%, transparent);
  }

  .chat-markdown :global(.md-tr-critical td) {
    background: color-mix(in srgb, var(--md-sys-color-error-container, #ffdad6) 52%, transparent);
  }

  .chat-markdown :global(.md-badge) {
    display: inline-flex;
    align-items: center;
    padding: 1px 8px;
    border-radius: 9999px;
    font-size: 0.72rem;
    font-weight: 700;
    letter-spacing: 0.02em;
  }

  .chat-markdown :global(.md-badge-critical) {
    background: var(--md-sys-color-error-container, #ffdad6);
    color: var(--md-sys-color-on-error-container, #410002);
  }

  .chat-markdown :global(.md-badge-high) {
    background: #ffedd5;
    color: #9a3412;
  }

  .chat-markdown :global(.md-badge-low) {
    background: var(--md-sys-color-tertiary-container, #cfe5ff);
    color: var(--md-sys-color-on-tertiary-container, #001d35);
  }

  .chat-markdown :global(.md-badge-normal) {
    background: #d1fae5;
    color: #065f46;
  }

  .chat-markdown :global(.md-callout) {
    margin: 10px 0;
    padding: 11px 14px;
    border-radius: var(--md-sys-shape-corner-medium, 12px);
    border-left: 4px solid var(--md-sys-color-primary, #006a6a);
    background: var(--md-sys-color-surface-container-low, #eff5f4);
  }

  .chat-markdown :global(.md-callout-urgent) {
    border-left-color: var(--md-sys-color-error, #ba1a1a);
    background: var(--md-sys-color-error-container, #ffdad6);
    color: var(--md-sys-color-on-error-container, #410002);
  }

  .chat-markdown :global(.md-callout-title) {
    font-size: 0.84rem;
    font-weight: 800;
    margin-bottom: 4px;
    color: var(--md-sys-color-on-error-container, #410002);
  }

  .chat-markdown :global(.md-redacted-pill) {
    display: inline-block;
    padding: 0 6px;
    border-radius: 6px;
    background: var(--md-sys-color-surface-container-highest, #dde4e3);
    font-family: var(--font-mono, ui-monospace, monospace);
    font-size: 0.8em;
    font-weight: 600;
  }

  .chat-markdown :global(.md-link) {
    color: var(--md-sys-color-primary, #006a6a);
    text-decoration: underline;
    text-underline-offset: 2px;
  }

  .chat-markdown :global(.md-inline-code) {
    padding: 1px 5px;
    border-radius: 5px;
    background: var(--md-sys-color-surface-container-highest, #dde4e3);
    font-size: 0.85em;
  }

  .chat-markdown :global(.md-pre) {
    margin: 10px 0;
    padding: 12px 14px;
    border-radius: var(--md-sys-shape-corner-medium, 12px);
    background: #161d1d;
    color: #e9efee;
    overflow-x: auto;
    font-size: 0.82rem;
  }

  @keyframes pulse {
    0%, 100% { opacity: 1; }
    50% { opacity: 0.45; }
  }

  @keyframes shimmer {
    0% { background-position: 200% 0; }
    100% { background-position: -200% 0; }
  }

  @media (max-width: 820px) {
    .privacy-pillars,
    .starter-grid {
      grid-template-columns: 1fr;
    }

    .post-response-disclaimer {
      flex-direction: column;
      align-items: flex-start;
    }
  }
</style>
