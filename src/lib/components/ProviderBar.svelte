<script lang="ts">
  import type { ProviderId, ProviderStatus } from '../types';

  interface Props {
    providers: ProviderStatus[];
    selectedProvider: ProviderId;
    piiScrubbingEnabled: boolean;
    checkingProviders: boolean;
    disabled: boolean;
    sidebarCollapsed: boolean;
    xaiPanelOpen?: boolean;
    onToggleSidebar: () => void;
    onSelectProvider: (provider: ProviderId) => void;
    onRefreshProviders: () => void;
    onTogglePiiScrubbing: (enabled: boolean) => void;
    onToggleXaiPanel?: () => void;
  }

  let {
    providers,
    selectedProvider,
    piiScrubbingEnabled,
    checkingProviders,
    disabled,
    sidebarCollapsed,
    xaiPanelOpen = false,
    onToggleSidebar,
    onSelectProvider,
    onRefreshProviders,
    onTogglePiiScrubbing,
    onToggleXaiPanel,
  }: Props = $props();

  const DEFAULT_PROVIDERS: Array<{ id: ProviderId; label: string; binary: string }> = [
    { id: 'antigravity', label: 'Antigravity', binary: 'agy' },
    { id: 'claude', label: 'Claude Code', binary: 'claude' },
    { id: 'codex', label: 'Codex', binary: 'codex' },
    { id: 'gemini', label: 'Gemini CLI', binary: 'gemini' },
  ];

  function findStatus(id: ProviderId): ProviderStatus | undefined {
    return providers.find((p) => p.id === id);
  }

  function getHealthState(status: ProviderStatus | undefined): 'ready' | 'warn' | 'missing' | 'unknown' {
    if (!status) return 'unknown';
    if (status.installed && status.authenticated && status.reachable) return 'ready';
    if (status.installed) return 'warn';
    return 'missing';
  }

  let activeStatus = $derived(findStatus(selectedProvider));
  let activeHealthState = $derived(getHealthState(activeStatus));
</script>

<header
  class="m3-top-app-bar"
  aria-label="AI CLI Provider Switcher and HCAI Controls"
  data-tauri-drag-region
>
  <div class="bar-row" data-tauri-drag-region>
  <div class="bar-left" data-tauri-drag-region>
    {#if sidebarCollapsed}
      <button
        type="button"
        class="md-icon-btn"
        title="Expand history drawer"
        aria-label="Expand history drawer"
        onclick={onToggleSidebar}
      >
        <svg viewBox="0 0 20 20" width="17" height="17" fill="none" aria-hidden="true">
          <rect x="2.5" y="3.5" width="15" height="13" rx="2.5" stroke="currentColor" stroke-width="1.5" />
          <path d="M7.5 3.5v13" stroke="currentColor" stroke-width="1.5" />
        </svg>
      </button>
    {/if}

    <!-- M3 Segmented Button Group for Local AI CLI Engines -->
    <div class="m3-segmented-group" role="radiogroup" aria-label="Select AI CLI Provider">
      {#each DEFAULT_PROVIDERS as item (item.id)}
        {@const st = findStatus(item.id)}
        {@const health = getHealthState(st)}
        {@const isSelected = selectedProvider === item.id}
        <button
          type="button"
          role="radio"
          aria-checked={isSelected}
          class="m3-segment-btn"
          class:selected={isSelected}
          {disabled}
          title={st ? `${st.name} (${st.binary}): ${st.statusMessage}` : `${item.label} (${item.binary})`}
          onclick={() => onSelectProvider(item.id)}
        >
          <span class={`health-dot ${health}`} aria-hidden="true"></span>
          <span class="provider-name">{item.label}</span>
        </button>
      {/each}
    </div>

    <div
      class={`m3-status-chip ${activeHealthState}`}
      title={activeStatus?.statusMessage ?? 'Checking CLI health…'}
    >
      <span class="status-text">
        {#if checkingProviders && !activeStatus}
          Checking CLI…
        {:else if activeStatus}
          {activeStatus.statusMessage || (activeStatus.reachable ? 'CLI Ready' : 'Not Installed')}
        {:else}
          CLI Pending
        {/if}
      </span>
      <button
        type="button"
        class="refresh-icon-btn"
        title="Re-check installed CLI binaries & authentication"
        aria-label="Refresh CLI provider health status"
        disabled={checkingProviders}
        onclick={onRefreshProviders}
      >
        <svg
          class:spinning={checkingProviders}
          viewBox="0 0 16 16"
          width="13"
          height="13"
          fill="none"
          aria-hidden="true"
        >
          <path
            d="M13.5 8a5.5 5.5 0 1 1-1.6-3.9M13.5 2.8v2.7h-2.7"
            stroke="currentColor"
            stroke-width="1.5"
            stroke-linecap="round"
            stroke-linejoin="round"
          />
        </svg>
      </button>
    </div>
  </div>

  <div class="bar-right" data-tauri-drag-region>
    <!-- Authentic M3 Switch for HCAI PII Auto-Scrub -->
    <button
      type="button"
      role="switch"
      aria-checked={piiScrubbingEnabled}
      class="m3-switch-control"
      {disabled}
      title="Human-Centered AI Control: automatically mask patient names, NIK/SSN, MRNs, DOBs, and addresses before prompts leave your device"
      onclick={() => onTogglePiiScrubbing(!piiScrubbingEnabled)}
    >
      <span class="switch-label">PII Auto-Scrub</span>
      <span class="m3-switch-track" class:checked={piiScrubbingEnabled} aria-hidden="true">
        <span class="m3-switch-thumb">
          {#if piiScrubbingEnabled}
            <svg viewBox="0 0 14 14" width="11" height="11" fill="none">
              <path
                d="M3 7.2 5.7 10 11 4.5"
                stroke="currentColor"
                stroke-width="2"
                stroke-linecap="round"
                stroke-linejoin="round"
              />
            </svg>
          {/if}
        </span>
      </span>
    </button>

    <!-- M3 Tonal Assist Chip: XAI & Evidence Standards -->
    <button
      type="button"
      class="m3-assist-chip"
      class:active={xaiPanelOpen}
      aria-pressed={xaiPanelOpen}
      aria-label="XAI & Evidence Standards"
      title="Open XAI & HCAI Transparency Side Sheet (Peer-Reviewed Journals & Official Guidelines Policy)"
      onclick={() => onToggleXaiPanel?.()}
    >
      <svg viewBox="0 0 18 18" width="15" height="15" fill="none" aria-hidden="true">
        <circle cx="9" cy="9" r="6.8" stroke="currentColor" stroke-width="1.6" />
        <path d="M9 8.2v3.8" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" />
        <circle cx="9" cy="5.8" r="0.9" fill="currentColor" />
      </svg>
      <span class="assist-chip-label">XAI &amp; Evidence Standards</span>
    </button>
  </div>
  </div>
</header>

<style>
  /* The bar adapts to its own width (not the window's): the drawer and side sheet
     change how much room it has. It stays on one row and sheds labels instead of wrapping. */
  .m3-top-app-bar {
    container-type: inline-size;
    padding: 10px 18px;
    background: var(--md-sys-color-surface-container-lowest);
    border-bottom: 1px solid var(--md-sys-color-outline-variant);
    flex-shrink: 0;
  }

  .bar-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }

  .bar-left {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
    flex: 1 1 auto;
  }

  @container (max-width: 900px) {
    .assist-chip-label {
      display: none;
    }

    .m3-assist-chip {
      padding: 0 10px;
    }
  }

  @container (max-width: 700px) {
    .status-text,
    .switch-label {
      display: none;
    }

    .m3-status-chip {
      padding-left: 4px;
      padding-right: 4px;
    }
  }

  @container (max-width: 520px) {
    .m3-segment-btn {
      padding: 0 8px;
      font-size: 0.74rem;
    }
  }

  /* M3 Segmented Button Group */
  .m3-segmented-group {
    flex-shrink: 0;
    display: inline-flex;
    align-items: center;
    border-radius: var(--md-sys-shape-corner-full);
    border: 1px solid var(--md-sys-color-outline-variant);
    background: var(--md-sys-color-surface-container-low);
    overflow: hidden;
  }

  .m3-segment-btn {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 34px;
    padding: 0 12px;
    border: none;
    border-right: 1px solid var(--md-sys-color-outline-variant);
    background: transparent;
    color: var(--md-sys-color-on-surface-variant);
    font-size: 0.79rem;
    font-weight: 600;
    white-space: nowrap;
    transition:
      background-color var(--md-sys-motion-duration-short) var(--md-sys-motion-easing-standard),
      color var(--md-sys-motion-duration-short) var(--md-sys-motion-easing-standard);
  }

  .m3-segment-btn:last-child {
    border-right: none;
  }

  .m3-segment-btn:hover:not(:disabled) {
    background: color-mix(in srgb, var(--md-sys-color-on-surface) 6%, transparent);
    color: var(--md-sys-color-on-surface);
  }

  .m3-segment-btn.selected {
    background: var(--md-sys-color-secondary-container);
    color: var(--md-sys-color-on-secondary-container);
    font-weight: 700;
  }

  .health-dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    flex-shrink: 0;
    background: var(--md-sys-color-outline);
  }

  .health-dot.ready {
    background: var(--md-sys-color-success);
    box-shadow: 0 0 0 2px var(--md-sys-color-success-container);
  }

  .health-dot.warn {
    background: var(--md-sys-color-warning);
    box-shadow: 0 0 0 2px var(--md-sys-color-warning-container);
  }

  .health-dot.missing {
    background: var(--md-sys-color-outline);
  }

  .m3-status-chip {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 30px;
    padding: 0 6px 0 11px;
    border-radius: var(--md-sys-shape-corner-full);
    background: var(--md-sys-color-surface-container-low);
    color: var(--md-sys-color-on-surface-variant);
    font-size: 0.74rem;
    font-weight: 500;
    max-width: 240px;
    min-width: 0;
    flex: 0 1 auto;
  }

  .m3-status-chip.ready {
    background: var(--md-sys-color-success-container);
    color: var(--md-sys-color-on-success-container);
  }

  .m3-status-chip.warn {
    background: var(--md-sys-color-warning-container);
    color: var(--md-sys-color-on-warning-container);
  }

  .status-text {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .refresh-icon-btn {
    width: 22px;
    height: 22px;
    border-radius: var(--md-sys-shape-corner-full);
    border: none;
    background: color-mix(in srgb, var(--md-sys-color-on-surface) 6%, transparent);
    color: currentColor;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
    transition: background-color var(--md-sys-motion-duration-short) var(--md-sys-motion-easing-standard);
  }

  .refresh-icon-btn:hover:not(:disabled) {
    background: color-mix(in srgb, var(--md-sys-color-on-surface) 14%, transparent);
  }

  .spinning {
    animation: spin 0.9s linear infinite;
  }

  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }

  .bar-right {
    display: flex;
    align-items: center;
    gap: 12px;
    flex-shrink: 0;
  }

  /* Authentic M3 Switch */
  .m3-switch-control {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    padding: 3px 6px;
    border: none;
    border-radius: var(--md-sys-shape-corner-full);
    background: transparent;
    color: var(--md-sys-color-on-surface);
    font-size: 0.78rem;
    font-weight: 600;
  }

  .m3-switch-control:disabled {
    opacity: 0.5;
  }

  .switch-label {
    white-space: nowrap;
    color: var(--md-sys-color-on-surface-variant);
  }

  .m3-switch-track {
    position: relative;
    width: 46px;
    height: 26px;
    border-radius: var(--md-sys-shape-corner-full);
    background: var(--md-sys-color-surface-container-highest);
    border: 2px solid var(--md-sys-color-outline);
    display: inline-flex;
    align-items: center;
    padding: 2px;
    transition:
      background-color var(--md-sys-motion-duration-short) var(--md-sys-motion-easing-standard),
      border-color var(--md-sys-motion-duration-short) var(--md-sys-motion-easing-standard);
  }

  .m3-switch-track.checked {
    background: var(--md-sys-color-primary);
    border-color: var(--md-sys-color-primary);
  }

  .m3-switch-thumb {
    width: 14px;
    height: 14px;
    border-radius: 50%;
    background: var(--md-sys-color-outline);
    color: var(--md-sys-color-on-primary-container);
    display: flex;
    align-items: center;
    justify-content: center;
    transform: translateX(2px);
    transition:
      transform var(--md-sys-motion-duration-short) var(--md-sys-motion-easing-standard),
      width var(--md-sys-motion-duration-short) var(--md-sys-motion-easing-standard),
      height var(--md-sys-motion-duration-short) var(--md-sys-motion-easing-standard),
      background-color var(--md-sys-motion-duration-short) var(--md-sys-motion-easing-standard);
  }

  .m3-switch-track.checked .m3-switch-thumb {
    width: 18px;
    height: 18px;
    background: var(--md-sys-color-on-primary);
    color: var(--md-sys-color-primary);
    transform: translateX(20px);
  }

  /* M3 Tonal Assist Chip */
  .m3-assist-chip {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 34px;
    padding: 0 13px;
    border-radius: var(--md-sys-shape-corner-small);
    border: 1px solid var(--md-sys-color-outline-variant);
    background: var(--md-sys-color-surface-container-low);
    color: var(--md-sys-color-on-surface);
    font-size: 0.78rem;
    font-weight: 600;
    white-space: nowrap;
    transition:
      background-color var(--md-sys-motion-duration-short) var(--md-sys-motion-easing-standard),
      border-color var(--md-sys-motion-duration-short) var(--md-sys-motion-easing-standard),
      color var(--md-sys-motion-duration-short) var(--md-sys-motion-easing-standard);
  }

  .m3-assist-chip:hover {
    background: var(--md-sys-color-surface-container);
  }

  .m3-assist-chip.active {
    background: var(--md-sys-color-tertiary-container);
    border-color: transparent;
    color: var(--md-sys-color-on-tertiary-container);
  }
</style>
