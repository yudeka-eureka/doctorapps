<script lang="ts">
  interface Props {
    open: boolean;
    readOnly?: boolean;
    acceptedAt?: string | null;
    busy?: boolean;
    onAccept: () => Promise<void> | void;
    onClose: () => void;
  }

  let {
    open,
    readOnly = false,
    acceptedAt = null,
    busy = false,
    onAccept,
    onClose,
  }: Props = $props();

  let checked = $state(false);

  $effect(() => {
    if (open && !readOnly) {
      checked = false;
    }
  });

  function formatAcceptedDate(iso: string | null): string | null {
    if (!iso) return null;
    const d = new Date(iso);
    if (Number.isNaN(d.getTime())) return iso;
    return d.toLocaleString(undefined, {
      dateStyle: 'medium',
      timeStyle: 'short',
    });
  }

  function handleBackdropClick() {
    if (readOnly) {
      onClose();
    }
  }

  function handleKeydown(event: KeyboardEvent) {
    if (open && readOnly && event.key === 'Escape') {
      onClose();
    }
  }
</script>

<svelte:window onkeydown={handleKeydown} />

{#if open}
  <!-- svelte-ignore a11y_click_events_have_key_events -->
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="m3-scrim" onclick={handleBackdropClick}>
    <div
      class="m3-dialog"
      role="dialog"
      aria-modal="true"
      aria-labelledby="terms-modal-title"
      tabindex="-1"
      onclick={(e) => e.stopPropagation()}
    >
      <div class="dialog-header">
        <div class="dialog-icon-badge" aria-hidden="true">
          <svg viewBox="0 0 24 24" width="24" height="24" fill="none">
            <path
              d="M12 2.5L4.5 5.8v5.5c0 5.1 3.2 9.8 7.5 11.2 4.3-1.4 7.5-6.1 7.5-11.2V5.8L12 2.5z"
              stroke="currentColor"
              stroke-width="1.8"
              style="fill: color-mix(in srgb, var(--md-sys-color-primary) 14%, transparent)"
            />
            <path
              d="M12 8v8M8 12h8"
              stroke="currentColor"
              stroke-width="2"
              stroke-linecap="round"
            />
          </svg>
        </div>

        <div class="header-copy">
          <div class="m3-label-eyebrow">
            {#if readOnly}
              Clinical Safety, XAI Evidence &amp; Local Privacy Charter
            {:else}
              First-Run Safety &amp; Privacy Acknowledgment Required
            {/if}
          </div>
          <h2 id="terms-modal-title" class="m3-headline">
            Terms of Use, Medical Disclaimer &amp; XAI Policy
          </h2>
        </div>

        {#if readOnly}
          <button
            type="button"
            class="md-icon-btn"
            aria-label="Close Terms and Privacy Modal"
            onclick={onClose}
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
        {/if}
      </div>

      <div class="dialog-body">
        <div class="m3-tonal-alert error">
          <div class="alert-header">
            <span class="alert-pill">EMERGENCY NOTICE</span>
          </div>
          <p>
            If you are experiencing chest pain, difficulty breathing, severe bleeding, sudden
            weakness, or critical lab panic values, <strong>stop using this app immediately</strong>
            and call emergency medical services or go to the nearest emergency room.
          </p>
        </div>

        <div class="policy-grid">
          <section class="m3-policy-card">
            <div class="card-tag primary">Educational Use</div>
            <h3>1. Not a Medical Diagnosis or Prescription</h3>
            <p>
              <strong>KonsultasiDokterAI</strong> translates medical terminology and prepares structured
              questions for a licensed physician. Outputs do <strong>not</strong> constitute a
              medical diagnosis, clinical judgment, or prescription plan, and must never delay
              professional medical care.
            </p>
          </section>

          <section class="m3-policy-card">
            <div class="card-tag secondary">HCAI Oversight</div>
            <h3>2. Human-Centered AI &amp; <em>Tindakan Pertama</em></h3>
            <p>
              Every response includes explainable reasoning, uncertainty cues, and contestable
              questions to counter automation bias. Any initial actions (<em>Tindakan Pertama</em>)
              are non-prescriptive starting points — never alter prescribed medications without your
              doctor's approval.
            </p>
          </section>

          <section class="m3-policy-card evidence-card">
            <div class="card-tag tertiary">XAI Evidence Standard — No Blogs</div>
            <h3>3. Peer-Reviewed Journals &amp; Official Guidelines Only</h3>
            <p>
              Clinical references prioritize <strong>peer-reviewed medical journals</strong>
              (NEJM, Lancet, JAMA, BMJ, PubMed/DOI) and <strong>official guidelines</strong> (WHO,
              CDC, ADA, AHA/ACC, ESC, NICE, KDIGO, PERKENI, PAPDI, Kemenkes PNPK). Health blogs and
              commercial portals are explicitly excluded and flagged if detected.
            </p>
          </section>

          <section class="m3-policy-card">
            <div class="card-tag primary">Local-First Vault</div>
            <h3>4. AES-256-GCM Storage &amp; Pre-Send PII Scrubbing</h3>
            <p>
              Conversations, PDF/DOCX extractions, and macOS Vision OCR run 100% locally and are
              encrypted at rest with <strong>AES-256-GCM</strong> (zero telemetry). Before prompts
              reach your chosen local AI CLI (Antigravity, Claude Code, Codex, Gemini CLI), PII/PHI
              scrubbing masks names, NIK/SSN, MRNs, DOBs, and addresses for your explicit review.
            </p>
          </section>
        </div>
      </div>

      <div class="dialog-footer">
        {#if !readOnly}
          <label class="m3-checkbox-row" for="terms-accept-checkbox">
            <input
              id="terms-accept-checkbox"
              type="checkbox"
              bind:checked={checked}
              disabled={busy}
            />
            <span>
              I understand that KonsultasiDokterAI is an educational preparation assistant—not a medical
              diagnostic device or physician—and I accept the Terms of Use, XAI Evidence Policy, &amp;
              Local Data Privacy Charter.
            </span>
          </label>
          <div class="footer-actions">
            <button
              type="button"
              class="md-btn-filled"
              disabled={!checked || busy}
              onclick={() => onAccept()}
            >
              {#if busy}
                Saving Acknowledgment…
              {:else}
                I Understand &amp; Accept
              {/if}
            </button>
          </div>
        {:else}
          <div class="readonly-footer">
            <div class="accepted-status">
              <span class="status-dot" aria-hidden="true"></span>
              {#if acceptedAt}
                Acknowledged on {formatAcceptedDate(acceptedAt)}
              {:else}
                Local-First AES-256-GCM Privacy Active
              {/if}
            </div>
            <button type="button" class="md-btn-tonal" onclick={onClose}>
              Close
            </button>
          </div>
        {/if}
      </div>
    </div>
  </div>
{/if}

<style>
  .m3-scrim {
    animation: md-enter-fade var(--md-sys-motion-duration-medium)
      var(--md-sys-motion-easing-standard) both;
    position: fixed;
    inset: 0;
    z-index: 1000;
    background: var(--md-sys-color-scrim);
    backdrop-filter: blur(4px);
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 20px;
  }

  .m3-dialog {
    animation: md-enter-scale var(--md-sys-motion-duration-medium4)
      var(--md-sys-motion-easing-emphasized-decelerate) both;
    width: 100%;
    max-width: 740px;
    max-height: 90vh;
    background: var(--md-sys-color-surface-container-high);
    border-radius: var(--md-sys-shape-corner-extra-large);
    box-shadow: var(--md-sys-elevation-3);
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }

  .dialog-header {
    display: flex;
    align-items: flex-start;
    gap: 14px;
    padding: 24px 24px 16px;
  }

  .dialog-icon-badge {
    width: 44px;
    height: 44px;
    border-radius: var(--md-sys-shape-corner-large);
    background: var(--md-sys-color-primary-container);
    color: var(--md-sys-color-on-primary-container);
    display: flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }

  .header-copy {
    flex: 1;
    min-width: 0;
  }

  .m3-label-eyebrow {
    font-size: 0.72rem;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--md-sys-color-primary);
    margin-bottom: 3px;
  }

  .m3-headline {
    margin: 0;
    font-size: 1.28rem;
    font-weight: 600;
    color: var(--md-sys-color-on-surface);
    line-height: 1.3;
    letter-spacing: -0.01em;
  }

  .dialog-body {
    padding: 0 24px 18px;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .m3-tonal-alert.error {
    background: var(--md-sys-color-error-container);
    color: var(--md-sys-color-on-error-container);
    border-radius: var(--md-sys-shape-corner-large);
    padding: 13px 16px;
  }

  .alert-header {
    margin-bottom: 5px;
  }

  .alert-pill {
    display: inline-block;
    font-size: 0.68rem;
    font-weight: 800;
    letter-spacing: 0.06em;
    background: var(--md-sys-color-error);
    color: var(--md-sys-color-on-error);
    padding: 2px 8px;
    border-radius: var(--md-sys-shape-corner-full);
  }

  .m3-tonal-alert.error p {
    margin: 0;
    font-size: 0.84rem;
    line-height: 1.48;
  }

  .policy-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 12px;
  }

  .m3-policy-card {
    background: var(--md-sys-color-surface-container-lowest);
    border-radius: var(--md-sys-shape-corner-large);
    padding: 14px 16px;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .m3-policy-card.evidence-card {
    background: var(--md-sys-color-tertiary-container);
    color: var(--md-sys-color-on-tertiary-container);
  }

  .m3-policy-card.evidence-card h3,
  .m3-policy-card.evidence-card p {
    color: var(--md-sys-color-on-tertiary-container);
  }

  .card-tag {
    align-self: flex-start;
    padding: 2px 9px;
    border-radius: var(--md-sys-shape-corner-full);
    font-size: 0.69rem;
    font-weight: 700;
    letter-spacing: 0.02em;
  }

  .card-tag.primary {
    background: var(--md-sys-color-primary-container);
    color: var(--md-sys-color-on-primary-container);
  }

  .card-tag.secondary {
    background: var(--md-sys-color-secondary-container);
    color: var(--md-sys-color-on-secondary-container);
  }

  .card-tag.tertiary {
    background: var(--md-sys-color-tertiary);
    color: var(--md-sys-color-on-tertiary);
  }

  .m3-policy-card h3 {
    margin: 0;
    font-size: 0.9rem;
    font-weight: 600;
    color: var(--md-sys-color-on-surface);
    line-height: 1.32;
  }

  .m3-policy-card p {
    margin: 0;
    font-size: 0.81rem;
    color: var(--md-sys-color-on-surface-variant);
    line-height: 1.5;
  }

  .dialog-footer {
    padding: 16px 24px 22px;
    border-top: 1px solid var(--md-sys-color-outline-variant);
    background: var(--md-sys-color-surface-container);
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .m3-checkbox-row {
    display: flex;
    align-items: flex-start;
    gap: 12px;
    cursor: pointer;
    font-size: 0.85rem;
    color: var(--md-sys-color-on-surface);
    font-weight: 500;
    line-height: 1.45;
    user-select: none;
  }

  .m3-checkbox-row input[type='checkbox'] {
    margin-top: 2px;
    width: 18px;
    height: 18px;
    accent-color: var(--md-sys-color-primary);
    flex-shrink: 0;
    cursor: pointer;
  }

  .footer-actions {
    display: flex;
    justify-content: flex-end;
  }

  .readonly-footer {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }

  .accepted-status {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    font-size: 0.82rem;
    font-weight: 600;
    color: var(--md-sys-color-success);
  }

  .status-dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--md-sys-color-success);
  }

  @media (max-width: 640px) {
    .policy-grid {
      grid-template-columns: 1fr;
    }
  }
</style>
