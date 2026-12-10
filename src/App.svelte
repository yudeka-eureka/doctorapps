<script lang="ts">
  import { onMount } from 'svelte';
  import {
    acceptTerms,
    checkProviders,
    createConversation,
    deleteConversation,
    exportDoctorBrief,
    fileToBase64,
    getConversation,
    getSettings,
    ingestDocument,
    listConversations,
    listProviderModels,
    previewPii,
    sendHealthMessage,
    subscribeStreamChunks,
    updateSettings,
  } from './lib/ipc';
  import { downloadMarkdownBrief, printDoctorBriefPdf } from './lib/export';
  import type {
    AppSettings,
    ConversationDetail,
    ConversationSummary,
    DocumentAttachment,
    ExportDoctorBriefResponse,
    ProviderId,
    ProviderStatus,
    ModelOption,
    ScrubResult,
  } from './lib/types';

  import Sidebar from './lib/components/Sidebar.svelte';
  import ProviderBar from './lib/components/ProviderBar.svelte';
  import ChatView from './lib/components/ChatView.svelte';
  import Composer from './lib/components/Composer.svelte';
  import RedactionModal from './lib/components/RedactionModal.svelte';
  import TermsGateModal from './lib/components/TermsGateModal.svelte';
  import DisclaimerFooter from './lib/components/DisclaimerFooter.svelte';

  const DEFAULT_ANALYZE_PROMPT =
    'Please analyze the attached medical document(s), explain key findings and any out-of-range biomarkers in plain language, suggest initial actions (Tindakan Pertama), prepare a doctor visit question list, explain your XAI reasoning & uncertainty, and cite only peer-reviewed medical journals or official clinical guidelines (no blogs).';

  let settings = $state<AppSettings>({
    termsAccepted: false,
    termsAcceptedAt: null,
    selectedProvider: 'antigravity',
    piiScrubbingEnabled: true,
    selectedModels: {},
  });

  let settingsLoaded = $state(false);
  let acceptingTerms = $state(false);
  let termsReviewOpen = $state(false);

  let providers = $state<ProviderStatus[]>([]);

  /** Picker entries per provider, loaded once per provider from the backend. */
  let modelOptionsByProvider = $state<Record<string, ModelOption[]>>({});
  let modelsLoading = $state(false);

  let activeProviderName = $derived(
    providers.find((p) => p.id === settings.selectedProvider)?.name ?? settings.selectedProvider
  );
  let activeModelOptions = $derived(modelOptionsByProvider[settings.selectedProvider] ?? []);
  let activeModel = $derived(settings.selectedModels?.[settings.selectedProvider] ?? '');

  $effect(() => {
    const provider = settings.selectedProvider;
    if (!settingsLoaded || modelOptionsByProvider[provider]) return;
    modelsLoading = true;
    listProviderModels(provider)
      .then((options) => {
        modelOptionsByProvider = { ...modelOptionsByProvider, [provider]: options };
      })
      .catch(() => {
        modelOptionsByProvider = { ...modelOptionsByProvider, [provider]: [] };
      })
      .finally(() => {
        modelsLoading = false;
      });
  });

  async function handleSelectModel(modelId: string) {
    const provider = settings.selectedProvider;
    const nextModels = { ...(settings.selectedModels ?? {}) };
    if (modelId) nextModels[provider] = modelId;
    else delete nextModels[provider];
    const updated: AppSettings = { ...settings, selectedModels: nextModels };
    settings = updated;
    try {
      settings = await updateSettings(updated);
    } catch (err) {
      errorMessage = err instanceof Error ? err.message : 'Failed to save the selected model.';
    }
  }

  let checkingProviders = $state(false);

  let conversations = $state<ConversationSummary[]>([]);
  let conversation = $state<ConversationDetail | null>(null);
  let sidebarCollapsed = $state(false);
  let xaiPanelOpen = $state(false);

  let pendingDocs = $state<DocumentAttachment[]>([]);
  let pendingMessage = $state('');
  // What the user actually typed for the message under review, so Cancel can hand it back.
  let pendingTyped = $state('');
  // The backend's own scrub of the pending message: the review dialog shows exactly this.
  let pendingScrub = $state<ScrubResult | null>(null);
  let composerDraft = $state('');
  let redactionModalOpen = $state(false);
  let ingestingCount = $state(0);

  let isStreaming = $state(false);
  let streamingText = $state('');
  let streamingConvId = $state<string | null>(null);

  let errorMessage = $state<string | null>(null);
  let exportBriefData = $state<ExportDoctorBriefResponse | null>(null);
  let briefCopied = $state(false);

  let termsModalOpen = $derived(
    settingsLoaded && (!settings.termsAccepted || termsReviewOpen)
  );
  let termsReadOnly = $derived(settings.termsAccepted && termsReviewOpen);

  async function bootstrapWorkspace() {
    errorMessage = null;
    try {
      const [loadedSettings, loadedConvs] = await Promise.all([
        getSettings(),
        listConversations(),
      ]);
      settings = loadedSettings;
      conversations = loadedConvs;
      settingsLoaded = true;
    } catch (err) {
      settingsLoaded = true;
      errorMessage =
        err instanceof Error
          ? `Backend connection error: ${err.message}`
          : 'Unable to reach the local KonsultasiDokterAI backend.';
    }

    refreshProviders();
  }

  async function refreshProviders() {
    checkingProviders = true;
    try {
      providers = await checkProviders();
    } catch (err) {
      console.warn('Provider health check failed:', err);
    } finally {
      checkingProviders = false;
    }
  }

  onMount(() => {
    const unsubscribe = subscribeStreamChunks((ev) => {
      const activeId = streamingConvId ?? conversation?.id ?? null;
      if (activeId && ev.conversationId !== activeId) {
        return;
      }
      if (ev.delta) {
        streamingText += ev.delta;
      }
      if (ev.error) {
        errorMessage = ev.error;
      }
    });

    bootstrapWorkspace();

    // Below this width the history drawer leaves too little room to read a consultation.
    const narrowWindow = window.matchMedia('(max-width: 1023px)');
    const collapseWhenNarrow = () => {
      if (narrowWindow.matches) sidebarCollapsed = true;
    };
    collapseWhenNarrow();
    narrowWindow.addEventListener('change', collapseWhenNarrow);

    return () => {
      unsubscribe();
      narrowWindow.removeEventListener('change', collapseWhenNarrow);
    };
  });

  async function handleAcceptTerms() {
    acceptingTerms = true;
    errorMessage = null;
    try {
      settings = await acceptTerms();
      termsReviewOpen = false;
    } catch (err) {
      errorMessage =
        err instanceof Error ? err.message : 'Failed to record Terms acceptance.';
    } finally {
      acceptingTerms = false;
    }
  }

  function handleOpenTerms() {
    if (settings.termsAccepted) {
      termsReviewOpen = true;
    }
  }

  async function handleSelectProvider(provider: ProviderId) {
    const updated: AppSettings = { ...settings, selectedProvider: provider };
    settings = updated;
    try {
      settings = await updateSettings(updated);
    } catch (err) {
      errorMessage =
        err instanceof Error ? err.message : 'Failed to update selected AI provider.';
    }
  }

  async function handleTogglePiiScrubbing(enabled: boolean) {
    const updated: AppSettings = { ...settings, piiScrubbingEnabled: enabled };
    settings = updated;
    try {
      settings = await updateSettings(updated);
    } catch (err) {
      errorMessage =
        err instanceof Error ? err.message : 'Failed to update PII scrubbing preference.';
    }
  }

  async function handleSelectConversation(id: string) {
    if (isStreaming) return;
    errorMessage = null;
    try {
      conversation = await getConversation(id);
      pendingDocs = [];
      pendingMessage = '';
      pendingTyped = '';
      pendingScrub = null;
    } catch (err) {
      errorMessage =
        err instanceof Error ? err.message : 'Failed to open encrypted conversation.';
    }
  }

  function handleNewConversation() {
    if (isStreaming) return;
    conversation = null;
    pendingDocs = [];
    pendingMessage = '';
    pendingTyped = '';
    pendingScrub = null;
    streamingText = '';
    errorMessage = null;
  }

  async function handleDeleteConversation(id: string) {
    if (isStreaming) return;
    errorMessage = null;
    try {
      await deleteConversation(id);
      if (conversation?.id === id) {
        conversation = null;
      }
      conversations = await listConversations();
    } catch (err) {
      errorMessage =
        err instanceof Error ? err.message : 'Failed to delete conversation.';
    }
  }

  async function handleUploadFiles(files: File[]): Promise<void> {
    if (!files.length) return;
    errorMessage = null;
    ingestingCount += files.length;
    try {
      for (const file of files) {
        const bytesBase64 = await fileToBase64(file);
        const doc = await ingestDocument(
          file.name,
          bytesBase64,
          conversation?.id ?? null
        );
        pendingDocs = [...pendingDocs, doc];
      }
    } catch (err) {
      errorMessage =
        err instanceof Error
          ? `Document ingestion failed: ${err.message}`
          : 'Failed to extract text from document.';
    } finally {
      ingestingCount = Math.max(0, ingestingCount - files.length);
    }
  }

  function handleRemoveDoc(docId: string) {
    pendingDocs = pendingDocs.filter((d) => d.id !== docId);
  }

  function handlePreviewRedaction(_doc: DocumentAttachment) {
    pendingMessage = '';
    pendingTyped = '';
    pendingScrub = null;
    redactionModalOpen = true;
  }

  async function handleQuickPrompt(prompt: string) {
    if (!settings.termsAccepted || isStreaming) return;
    await handleSend(prompt);
  }

  async function handleSend(text: string) {
    if (!settings.termsAccepted || isStreaming) return;
    const trimmed = text.trim();
    if (!trimmed && pendingDocs.length === 0) return;

    const promptToSend = trimmed || DEFAULT_ANALYZE_PROMPT;
    errorMessage = null;

    try {
      if (settings.piiScrubbingEnabled) {
        // Every outgoing message is reviewed: automatic detection can miss free-form
        // names and addresses, so "nothing detected" must not mean "sent unseen".
        let scrub: ScrubResult | null = null;
        try {
          scrub = await previewPii(promptToSend);
        } catch {
          scrub = null;
        }
        pendingScrub = scrub;
        pendingMessage = promptToSend;
        pendingTyped = trimmed;
        redactionModalOpen = true;
        return;
      }

      await dispatchHealthMessage(promptToSend, null, false);
    } catch (err) {
      errorMessage =
        err instanceof Error ? err.message : 'Failed to prepare health consultation.';
    }
  }

  function handleCancelRedaction() {
    redactionModalOpen = false;
    // Hand the unsent question back to the composer instead of discarding it.
    if (pendingTyped && !composerDraft.trim()) {
      composerDraft = pendingTyped;
    }
    pendingMessage = '';
    pendingTyped = '';
    pendingScrub = null;
  }

  async function handleConfirmRedactedSend(
    overrides: Record<string, string>,
    useScrubbed: boolean
  ) {
    redactionModalOpen = false;
    const msg = pendingMessage.trim() || DEFAULT_ANALYZE_PROMPT;
    await dispatchHealthMessage(msg, overrides, useScrubbed);
  }

  async function dispatchHealthMessage(
    content: string,
    overrides: Record<string, string> | null,
    useScrubbed: boolean
  ) {
    errorMessage = null;
    try {
      let activeConv = conversation;
      if (!activeConv) {
        activeConv = await createConversation(null);
        conversation = activeConv;
        conversations = await listConversations();
      }

      const targetConvId = activeConv.id;
      const docsToSend = [...pendingDocs];
      const attachmentIds = docsToSend.map((d) => d.id);

      pendingDocs = [];
      pendingMessage = '';
      pendingTyped = '';
      pendingScrub = null;

      const existingDocIds = new Set(activeConv.documents.map((d) => d.id));
      const optimisticDocs = [
        ...activeConv.documents,
        ...docsToSend.filter((d) => !existingDocIds.has(d.id)),
      ];

      conversation = {
        ...activeConv,
        messages: [
          ...activeConv.messages,
          {
            id: `pending-user-${Date.now()}`,
            conversationId: targetConvId,
            role: 'user',
            content,
            provider: settings.selectedProvider,
            attachmentIds,
            disclaimerAppended: false,
            createdAt: new Date().toISOString(),
          },
        ],
        documents: optimisticDocs,
      };

      streamingConvId = targetConvId;
      streamingText = '';
      isStreaming = true;

      await sendHealthMessage({
        conversationId: targetConvId,
        content,
        provider: settings.selectedProvider,
        attachmentIds,
        scrubbedOverrides: overrides,
        useScrubbed,
      });

      const [refreshedConv, refreshedList] = await Promise.all([
        getConversation(targetConvId),
        listConversations(),
      ]);
      conversation = refreshedConv;
      conversations = refreshedList;
    } catch (err) {
      errorMessage =
        err instanceof Error ? err.message : 'AI CLI health analysis failed.';
      if (conversation?.id) {
        try {
          conversation = await getConversation(conversation.id);
          conversations = await listConversations();
        } catch {
          // keep current view on recovery error
        }
      }
    } finally {
      isStreaming = false;
      streamingText = '';
      streamingConvId = null;
    }
  }

  async function handleExportBrief() {
    if (!conversation) return;
    errorMessage = null;
    briefCopied = false;
    try {
      exportBriefData = await exportDoctorBrief(conversation.id);
    } catch (err) {
      errorMessage =
        err instanceof Error ? err.message : 'Failed to generate Doctor Visit Brief.';
    }
  }

  async function handleCopyBrief() {
    if (!exportBriefData) return;
    try {
      await navigator.clipboard.writeText(exportBriefData.markdown);
      briefCopied = true;
      setTimeout(() => {
        briefCopied = false;
      }, 2200);
    } catch {
      // ignore clipboard errors in restricted frames
    }
  }
</script>

<div class="m3-desktop-shell" data-tauri-drag-region>
  <!-- Left Pane: M3 Navigation Rail + Collapsible Desktop Drawer -->
  <Sidebar
    {conversations}
    activeConversationId={conversation?.id ?? null}
    collapsed={sidebarCollapsed}
    disabled={!settings.termsAccepted || isStreaming}
    {xaiPanelOpen}
    onSelectConversation={handleSelectConversation}
    onNewConversation={handleNewConversation}
    onDeleteConversation={handleDeleteConversation}
    onToggleCollapse={() => (sidebarCollapsed = !sidebarCollapsed)}
    onToggleXaiPanel={() => (xaiPanelOpen = !xaiPanelOpen)}
    onOpenPrivacy={handleOpenTerms}
  />

  <!-- Center Pane: M3 Elevated Rounded Main Canvas -->
  <div class="m3-main-canvas">
    <ProviderBar
      {providers}
      selectedProvider={settings.selectedProvider}
      piiScrubbingEnabled={settings.piiScrubbingEnabled}
      {checkingProviders}
      disabled={!settings.termsAccepted || isStreaming}
      {sidebarCollapsed}
      {xaiPanelOpen}
      onToggleSidebar={() => (sidebarCollapsed = !sidebarCollapsed)}
      onSelectProvider={handleSelectProvider}
      onRefreshProviders={refreshProviders}
      onTogglePiiScrubbing={handleTogglePiiScrubbing}
      onToggleXaiPanel={() => (xaiPanelOpen = !xaiPanelOpen)}
    />

    {#if errorMessage}
      <div class="m3-error-banner" role="alert">
        <div class="error-banner-text">
          <strong>Notice:</strong>
          <span>{errorMessage}</span>
        </div>
        <div class="error-banner-actions">
          <button type="button" class="retry-btn" onclick={bootstrapWorkspace}>
            Retry
          </button>
          <button
            type="button"
            class="dismiss-btn"
            aria-label="Dismiss notice"
            onclick={() => (errorMessage = null)}
          >
            ✕
          </button>
        </div>
      </div>
    {/if}

    <main class="chat-stage">
      <ChatView
        {conversation}
        {streamingText}
        {isStreaming}
        activeProvider={settings.selectedProvider}
        onQuickPrompt={handleQuickPrompt}
        onExportBrief={handleExportBrief}
        onOpenTerms={handleOpenTerms}
        onChallengePoint={(q) => handleSend(q)}
      />
    </main>

    {#if ingestingCount > 0}
      <div class="ingest-progress-bar" role="status">
        <span class="pulse-dot" aria-hidden="true"></span>
        Extracting document text &amp; scanning PII/PHI locally ({ingestingCount}
        {ingestingCount === 1 ? 'file' : 'files'})…
      </div>
    {/if}

    <div class="composer-dock">
      <Composer
        disabled={!settings.termsAccepted}
        {isStreaming}
        piiScrubbingEnabled={settings.piiScrubbingEnabled}
        {pendingDocs}
        onUploadFiles={handleUploadFiles}
        onRemoveDoc={handleRemoveDoc}
        onPreviewRedaction={handlePreviewRedaction}
        onSend={handleSend}
        bind:draft={composerDraft}
        providerName={activeProviderName}
        modelOptions={activeModelOptions}
        selectedModel={activeModel}
        {modelsLoading}
        onSelectModel={handleSelectModel}
      />
    </div>

    <DisclaimerFooter onOpenTerms={handleOpenTerms} />
  </div>

  <!-- Right Pane (Toggleable M3 Side Sheet): XAI & HCAI Transparency Panel -->
  {#if xaiPanelOpen}
    <aside class="m3-side-sheet" aria-label="XAI and HCAI Transparency Side Sheet">
      <div class="sheet-header">
        <div>
          <span class="sheet-eyebrow">Explainable &amp; Human-Centered AI</span>
          <h2>XAI &amp; Evidence Standards</h2>
        </div>
        <button
          type="button"
          class="md-icon-btn"
          aria-label="Close XAI & HCAI Transparency Side Sheet"
          onclick={() => (xaiPanelOpen = false)}
        >
          <svg viewBox="0 0 20 20" width="18" height="18" fill="none" aria-hidden="true">
            <path
              d="M5 5l10 10M15 5L5 15"
              stroke="currentColor"
              stroke-width="1.8"
              stroke-linecap="round"
            />
          </svg>
        </button>
      </div>

      <div class="sheet-body">
        <section class="sheet-card evidence-highlight">
          <div class="sheet-card-title">
            <span class="tier-dot tertiary"></span>
            <h3>Strict Evidence Hierarchy (No Blogs)</h3>
          </div>
          <p class="sheet-desc">
            Every clinical explanation prioritizes verifiable scientific literature and official
            practice standards — never health blogs or commercial portals.
          </p>
          <ul class="evidence-tiers">
            <li>
              <span class="tier-pill journal">Tier 1 · Journals</span>
              <span>Peer-reviewed journals (NEJM, Lancet, JAMA, BMJ, Diabetes Care, Circulation, PubMed/DOI).</span>
            </li>
            <li>
              <span class="tier-pill guideline">Tier 2 · Guidelines</span>
              <span>Official bodies (WHO, CDC, ADA, AHA/ACC, ESC, NICE, KDIGO, PERKENI, PAPDI, Kemenkes PNPK).</span>
            </li>
            <li>
              <span class="tier-pill blocked">Blocked · Blogs</span>
              <span>Consumer health blogs &amp; forums are excluded and flagged with a warning badge if detected.</span>
            </li>
          </ul>
        </section>

        <section class="sheet-card">
          <div class="sheet-card-title">
            <span class="tier-dot primary"></span>
            <h3>Human-Centered AI (HCAI) Safeguards</h3>
          </div>
          <div class="hcai-item">
            <div class="hcai-row">
              <strong>Human-in-the-Loop PII Control</strong>
              <span class="status-pill" class:on={settings.piiScrubbingEnabled}>
                {settings.piiScrubbingEnabled ? 'ACTIVE' : 'OFF'}
              </span>
            </div>
            <p>
              Patient identifiers are masked locally and shown in a review dialog before any prompt
              leaves your machine.
            </p>
          </div>
          <div class="hcai-item">
            <strong>Automation-Bias Mitigation</strong>
            <p>
              Outputs are framed as plain-language lab literacy and doctor-visit questions, never as
              final diagnoses or prescriptions.
            </p>
          </div>
          <div class="hcai-item">
            <strong>Interactive Contestability</strong>
            <p>
              Use <em>Clarify with AI</em> on any Doctor Preparation item to challenge assumptions,
              ask for alternative explanations, or inspect evidence limits.
            </p>
          </div>
        </section>

        <section class="sheet-card">
          <div class="sheet-card-title">
            <span class="tier-dot secondary"></span>
            <h3>XAI Confidence Calibration</h3>
          </div>
          <div class="calibration-list">
            <div class="cal-row">
              <span class="cal-badge high">High Alignment</span>
              <span>Consistent with extracted lab ranges &amp; official guidelines.</span>
            </div>
            <div class="cal-row">
              <span class="cal-badge mid">Contextual</span>
              <span>Depends on clinical history, medications, and physical exam.</span>
            </div>
            <div class="cal-row">
              <span class="cal-badge low">Missing Data</span>
              <span>Incomplete scan or non-specific symptom — verify with physician.</span>
            </div>
          </div>
        </section>
      </div>
    </aside>
  {/if}
</div>

<RedactionModal
  open={redactionModalOpen}
  documents={pendingDocs}
  {pendingMessage}
  promptScrub={pendingScrub}
  onConfirmSend={handleConfirmRedactedSend}
  onClose={handleCancelRedaction}
/>

<TermsGateModal
  open={termsModalOpen}
  readOnly={termsReadOnly}
  acceptedAt={settings.termsAcceptedAt}
  busy={acceptingTerms}
  onAccept={handleAcceptTerms}
  onClose={() => (termsReviewOpen = false)}
/>

{#if exportBriefData}
  <!-- svelte-ignore a11y_click_events_have_key_events -->
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="brief-scrim" onclick={() => (exportBriefData = null)}>
    <div
      class="brief-dialog"
      role="dialog"
      aria-modal="true"
      aria-labelledby="brief-dialog-title"
      tabindex="-1"
      onclick={(e) => e.stopPropagation()}
    >
      <div class="brief-header">
        <div>
          <span class="brief-eyebrow">Consultation Preparation Summary</span>
          <h2 id="brief-dialog-title">Doctor Visit Brief — {exportBriefData.title}</h2>
        </div>
        <button
          type="button"
          class="md-icon-btn"
          aria-label="Close Doctor Visit Brief modal"
          onclick={() => (exportBriefData = null)}
        >
          <svg viewBox="0 0 20 20" width="18" height="18" fill="none" aria-hidden="true">
            <path
              d="M5 5l10 10M15 5L5 15"
              stroke="currentColor"
              stroke-width="1.8"
              stroke-linecap="round"
            />
          </svg>
        </button>
      </div>

      <pre class="brief-preview">{exportBriefData.markdown}</pre>

      <div class="brief-footer">
        <button type="button" class="md-btn-outlined" onclick={handleCopyBrief}>
          {briefCopied ? 'Copied to Clipboard ✓' : 'Copy Markdown'}
        </button>
        <div class="brief-primary-actions">
          <button
            type="button"
            class="md-btn-tonal"
            onclick={() => {
              if (exportBriefData) {
                downloadMarkdownBrief(exportBriefData.title, exportBriefData.markdown);
              }
            }}
          >
            Download Markdown (.md)
          </button>
          <button
            type="button"
            class="md-btn-filled"
            onclick={() => {
              if (exportBriefData) {
                void printDoctorBriefPdf(exportBriefData.title, exportBriefData.markdown).catch(
                  (err) => {
                    errorMessage = `Print failed: ${err instanceof Error ? err.message : String(err)}`;
                  }
                );
              }
            }}
          >
            Print / Save as PDF
          </button>
        </div>
      </div>
    </div>
  </div>
{/if}

<style>
  /* Authentic Material Design 3 Desktop 3-Pane Adaptive Shell */
  .m3-desktop-shell {
    display: flex;
    width: 100%;
    height: 100vh;
    overflow: hidden;
    background: var(--md-sys-color-surface-container-low);
    gap: 10px;
    padding-right: 10px;
  }

  /* macOS: the shell shows the window's translucent sidebar material; the canvas stays opaque. */
  :global(html.tauri-macos) .m3-desktop-shell {
    background: transparent;
  }

  :global(html.tauri-macos) .m3-main-canvas {
    border-radius: 16px;
    box-shadow:
      0 0 0 0.5px color-mix(in srgb, var(--md-sys-color-on-surface) 8%, transparent),
      0 2px 10px rgba(var(--md-sys-color-shadow-rgb), 0.1);
    border-color: transparent;
    /* Content pane uses the window background tone, like the main area of Mail or Notes. */
    background: var(--md-sys-color-surface);
  }

  .m3-main-canvas {
    flex: 1;
    min-width: 0;
    margin: 10px 0;
    border-radius: 24px;
    background: var(--md-sys-color-surface-container-lowest);
    border: 1px solid var(--md-sys-color-outline-variant);
    box-shadow: var(--md-sys-elevation-1);
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }

  .m3-error-banner {
    animation: md-enter-down var(--md-sys-motion-duration-medium4)
      var(--md-sys-motion-easing-emphasized-decelerate) both;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 9px 18px;
    background: var(--md-sys-color-error-container);
    color: var(--md-sys-color-on-error-container);
    font-size: 0.82rem;
    flex-shrink: 0;
  }

  .error-banner-text {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }

  .error-banner-actions {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-shrink: 0;
  }

  .retry-btn {
    padding: 4px 12px;
    border-radius: var(--md-sys-shape-corner-full);
    border: 1px solid var(--md-sys-color-on-error-container);
    background: transparent;
    color: var(--md-sys-color-on-error-container);
    font-size: 0.75rem;
    font-weight: 600;
  }

  .dismiss-btn {
    border: none;
    background: transparent;
    color: var(--md-sys-color-on-error-container);
    padding: 2px 6px;
    font-size: 0.85rem;
  }

  .chat-stage {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    background: var(--md-sys-color-surface);
  }

  .ingest-progress-bar {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    padding: 7px 16px;
    background: var(--md-sys-color-primary-container);
    color: var(--md-sys-color-on-primary-container);
    font-size: 0.79rem;
    font-weight: 600;
    flex-shrink: 0;
  }

  .pulse-dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--md-sys-color-primary);
    animation: pulse 1.1s ease-in-out infinite;
  }

  @keyframes pulse {
    0%,
    100% {
      opacity: 0.35;
      transform: scale(0.9);
    }
    50% {
      opacity: 1;
      transform: scale(1.15);
    }
  }

  .composer-dock {
    flex-shrink: 0;
    padding: 6px 18px 10px;
    background: var(--md-sys-color-surface);
  }

  /* ==========================================================================
     Right Pane: Toggleable M3 Side Sheet (320px, 24px radius)
     ========================================================================== */
  .m3-side-sheet {
    animation: md-enter-from-right var(--md-sys-motion-duration-long2)
      var(--md-sys-motion-easing-emphasized-decelerate) both;
    width: 320px;
    flex-shrink: 0;
    margin: 10px 0;
    border-radius: 24px;
    background: var(--md-sys-color-surface-container-low);
    border: 1px solid var(--md-sys-color-outline-variant);
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }

  .sheet-header {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 10px;
    padding: 18px 16px 12px 18px;
    border-bottom: 1px solid var(--md-sys-color-outline-variant);
    background: var(--md-sys-color-surface-container-lowest);
  }

  .sheet-eyebrow {
    display: block;
    font-size: 0.68rem;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--md-sys-color-tertiary);
    margin-bottom: 2px;
  }

  .sheet-header h2 {
    margin: 0;
    font-size: 1rem;
    font-weight: 700;
    color: var(--md-sys-color-on-surface);
  }

  .sheet-body {
    flex: 1;
    overflow-y: auto;
    padding: 12px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .sheet-card {
    background: var(--md-sys-color-surface-container-lowest);
    border-radius: var(--md-sys-shape-corner-large);
    padding: 13px 14px;
    display: flex;
    flex-direction: column;
    gap: 9px;
  }

  .sheet-card.evidence-highlight {
    background: var(--md-sys-color-tertiary-container);
    color: var(--md-sys-color-on-tertiary-container);
  }

  .sheet-card-title {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .sheet-card-title h3 {
    margin: 0;
    font-size: 0.85rem;
    font-weight: 700;
    color: inherit;
  }

  .tier-dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    flex-shrink: 0;
  }

  .tier-dot.primary {
    background: var(--md-sys-color-primary);
  }

  .tier-dot.secondary {
    background: var(--md-sys-color-secondary);
  }

  .tier-dot.tertiary {
    background: var(--md-sys-color-tertiary);
  }

  .sheet-desc {
    margin: 0;
    font-size: 0.77rem;
    line-height: 1.45;
    opacity: 0.92;
  }

  .evidence-tiers {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
    font-size: 0.75rem;
    line-height: 1.4;
  }

  .evidence-tiers li {
    display: flex;
    flex-direction: column;
    gap: 3px;
    padding: 7px 9px;
    border-radius: var(--md-sys-shape-corner-medium);
    background: color-mix(in srgb, var(--md-sys-color-surface-container-lowest) 70%, transparent);
    color: var(--md-sys-color-on-surface);
  }

  .tier-pill {
    align-self: flex-start;
    padding: 1px 7px;
    border-radius: var(--md-sys-shape-corner-full);
    font-size: 0.67rem;
    font-weight: 700;
  }

  .tier-pill.journal {
    background: var(--md-sys-color-primary);
    color: var(--md-sys-color-on-primary);
  }

  .tier-pill.guideline {
    background: var(--md-sys-color-tertiary);
    color: var(--md-sys-color-on-tertiary);
  }

  .tier-pill.blocked {
    background: var(--md-sys-color-error-container);
    color: var(--md-sys-color-on-error-container);
  }

  .hcai-item {
    display: flex;
    flex-direction: column;
    gap: 3px;
    padding-top: 6px;
    border-top: 1px solid var(--md-sys-color-surface-container);
  }

  .hcai-item:first-of-type {
    padding-top: 0;
    border-top: none;
  }

  .hcai-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .hcai-item strong {
    font-size: 0.78rem;
    color: var(--md-sys-color-on-surface);
  }

  .hcai-item p {
    margin: 0;
    font-size: 0.75rem;
    color: var(--md-sys-color-on-surface-variant);
    line-height: 1.44;
  }

  .status-pill {
    font-size: 0.65rem;
    font-weight: 700;
    padding: 2px 7px;
    border-radius: var(--md-sys-shape-corner-full);
    background: var(--md-sys-color-warning-container);
    color: var(--md-sys-color-on-warning-container);
  }

  .status-pill.on {
    background: var(--md-sys-color-success-container);
    color: var(--md-sys-color-on-success-container);
  }

  .calibration-list {
    display: flex;
    flex-direction: column;
    gap: 7px;
  }

  .cal-row {
    display: flex;
    flex-direction: column;
    gap: 3px;
    font-size: 0.75rem;
    color: var(--md-sys-color-on-surface-variant);
    line-height: 1.4;
  }

  .cal-badge {
    align-self: flex-start;
    padding: 1px 8px;
    border-radius: var(--md-sys-shape-corner-full);
    font-size: 0.68rem;
    font-weight: 700;
  }

  .cal-badge.high {
    background: var(--md-sys-color-success-container);
    color: var(--md-sys-color-on-success-container);
  }

  .cal-badge.mid {
    background: var(--md-sys-color-secondary-container);
    color: var(--md-sys-color-on-secondary-container);
  }

  .cal-badge.low {
    background: var(--md-sys-color-warning-container);
    color: var(--md-sys-color-on-warning-container);
  }

  /* ==========================================================================
     Doctor Visit Brief M3 Dialog
     ========================================================================== */
  .brief-scrim {
    animation: md-enter-fade var(--md-sys-motion-duration-medium)
      var(--md-sys-motion-easing-standard) both;
    position: fixed;
    inset: 0;
    z-index: 960;
    background: var(--md-sys-color-scrim);
    backdrop-filter: blur(4px);
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 20px;
  }

  .brief-dialog {
    animation: md-enter-scale var(--md-sys-motion-duration-medium4)
      var(--md-sys-motion-easing-emphasized-decelerate) both;
    width: 100%;
    max-width: 740px;
    max-height: 86vh;
    background: var(--md-sys-color-surface-container-high);
    border-radius: var(--md-sys-shape-corner-extra-large);
    box-shadow: var(--md-sys-elevation-3);
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }

  .brief-header {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 12px;
    padding: 22px 24px 14px;
  }

  .brief-eyebrow {
    display: block;
    font-size: 0.71rem;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--md-sys-color-primary);
    margin-bottom: 2px;
  }

  .brief-header h2 {
    margin: 0;
    font-size: 1.12rem;
    font-weight: 600;
    color: var(--md-sys-color-on-surface);
  }

  .brief-preview {
    margin: 0 20px;
    padding: 16px 18px;
    border-radius: var(--md-sys-shape-corner-large);
    overflow-y: auto;
    flex: 1;
    font-size: 0.81rem;
    line-height: 1.55;
    white-space: pre-wrap;
    word-break: break-word;
    background: var(--md-sys-color-surface-container-lowest);
    color: var(--md-sys-color-on-surface-variant);
  }

  .brief-footer {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding: 16px 24px 20px;
    flex-wrap: wrap;
  }

  .brief-primary-actions {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  /* Below 1200px there is no room for a third column: the sheet floats over the canvas. */
  @media (max-width: 1199px) {
    .m3-side-sheet {
      position: fixed;
      top: 0;
      right: 10px;
      bottom: 0;
      z-index: 900;
      width: min(320px, calc(100vw - 108px));
      box-shadow: var(--md-sys-elevation-3);
    }
  }
</style>
