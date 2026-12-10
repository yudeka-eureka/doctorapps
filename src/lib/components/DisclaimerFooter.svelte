<script lang="ts">
  interface Props {
    onOpenTerms: () => void;
  }

  let { onOpenTerms }: Props = $props();
</script>

<footer class="m3-disclaimer-bar" aria-label="Persistent Medical Disclaimer">
  <div class="disclaimer-copy">
    <span class="m3-caution-chip">
      <svg viewBox="0 0 16 16" width="12" height="12" fill="none" aria-hidden="true">
        <path
          d="M8 2.2 14 13H2L8 2.2Z"
          stroke="currentColor"
          stroke-width="1.5"
          stroke-linejoin="round"
        />
        <path d="M8 6.2v3.1" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" />
        <circle cx="8" cy="11.2" r="0.8" fill="currentColor" />
      </svg>
      Educational Only
    </span>
    <span
      class="disclaimer-text"
      title="Not a medical diagnosis or prescription. Verify Tindakan Pertama with a licensed physician; call emergency services for urgent symptoms."
    >
      <strong>Not a medical diagnosis or prescription.</strong>
      Verify <em>Tindakan Pertama</em> with a licensed physician; call emergency services for urgent symptoms.
    </span>
  </div>

  <div class="disclaimer-meta">
    <span class="m3-vault-chip" title="All local conversations and extracted labs are encrypted with AES-256-GCM">
      <svg viewBox="0 0 16 16" width="12" height="12" fill="none" aria-hidden="true">
        <rect x="3" y="7" width="10" height="7" rx="1.8" stroke="currentColor" stroke-width="1.5" />
        <path d="M5.2 7V5a2.8 2.8 0 0 1 5.6 0v2" stroke="currentColor" stroke-width="1.5" />
      </svg>
      AES-256-GCM Vault
    </span>
    <button type="button" class="m3-terms-link" onclick={onOpenTerms}>
      Terms &amp; Privacy
    </button>
  </div>
</footer>

<style>
  .m3-disclaimer-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 8px 18px;
    background: var(--md-sys-color-surface-container-low);
    border-top: 1px solid var(--md-sys-color-outline-variant);
    font-size: 0.76rem;
    color: var(--md-sys-color-on-surface-variant);
    flex-shrink: 0;
  }

  .disclaimer-copy {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    flex: 1;
  }

  .m3-caution-chip {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 2px 9px;
    border-radius: var(--md-sys-shape-corner-full);
    background: var(--md-sys-color-warning-container);
    color: var(--md-sys-color-on-warning-container);
    font-weight: 700;
    font-size: 0.7rem;
    letter-spacing: 0.02em;
    white-space: nowrap;
    flex-shrink: 0;
  }

  .disclaimer-text {
    color: var(--md-sys-color-on-surface-variant);
    line-height: 1.35;
    /* One line at every width: the key sentence comes first, the rest truncates. */
    min-width: 0;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .disclaimer-text strong {
    color: var(--md-sys-color-on-surface);
  }

  .disclaimer-meta {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-shrink: 0;
  }

  .m3-vault-chip {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 2px 9px;
    border-radius: var(--md-sys-shape-corner-full);
    background: var(--md-sys-color-secondary-container);
    color: var(--md-sys-color-on-secondary-container);
    font-size: 0.71rem;
    font-weight: 600;
    white-space: nowrap;
  }

  .m3-terms-link {
    border: none;
    background: transparent;
    padding: 3px 8px;
    border-radius: var(--md-sys-shape-corner-full);
    color: var(--md-sys-color-primary);
    font-weight: 600;
    font-size: 0.76rem;
    white-space: nowrap;
    transition: background-color var(--md-sys-motion-duration-short) var(--md-sys-motion-easing-standard);
  }

  @media (max-width: 1100px) {
    .m3-vault-chip {
      display: none;
    }
  }

  .m3-terms-link:hover {
    background: color-mix(in srgb, var(--md-sys-color-primary) 8%, transparent);
  }
</style>
