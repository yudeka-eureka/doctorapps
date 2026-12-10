<script lang="ts">
  import type { ConversationSummary } from '../types';
  import { slide } from 'svelte/transition';
  import { cubicOut } from 'svelte/easing';

  interface Props {
    conversations: ConversationSummary[];
    activeConversationId: string | null;
    collapsed: boolean;
    disabled: boolean;
    xaiPanelOpen?: boolean;
    onSelectConversation: (id: string) => void;
    onNewConversation: () => void;
    onDeleteConversation: (id: string) => void;
    onToggleCollapse: () => void;
    onToggleXaiPanel?: () => void;
    onOpenPrivacy?: () => void;
  }

  let {
    conversations,
    activeConversationId,
    collapsed,
    disabled,
    xaiPanelOpen = false,
    onSelectConversation,
    onNewConversation,
    onDeleteConversation,
    onToggleCollapse,
    onToggleXaiPanel,
    onOpenPrivacy,
  }: Props = $props();

  let filterQuery = $state('');
  // Deleting a consultation is permanent, so it takes a second, explicit click.
  let confirmingDeleteId = $state<string | null>(null);

  let filteredConversations = $derived(
    filterQuery.trim()
      ? conversations.filter((c) =>
          c.title.toLowerCase().includes(filterQuery.trim().toLowerCase())
        )
      : conversations
  );

  function formatRelativeTime(iso: string): string {
    if (!iso) return '';
    const date = new Date(iso);
    if (Number.isNaN(date.getTime())) return '';
    const diffMs = Date.now() - date.getTime();
    const diffMins = Math.floor(diffMs / 60000);
    if (diffMins < 1) return 'Just now';
    if (diffMins < 60) return `${diffMins}m ago`;
    const diffHours = Math.floor(diffMins / 60);
    if (diffHours < 24) return `${diffHours}h ago`;
    return date.toLocaleDateString(undefined, { month: 'short', day: 'numeric' });
  }

  function formatProviderLabel(provider: string | null): string | null {
    if (!provider) return null;
    const map: Record<string, string> = {
      antigravity: 'Antigravity',
      claude: 'Claude',
      codex: 'Codex',
      gemini: 'Gemini',
    };
    return map[provider.toLowerCase()] ?? provider;
  }

  function handleConsultationsRailClick() {
    if (collapsed) {
      onToggleCollapse();
    }
  }
</script>

<div class="m3-nav-shell">
  <!-- Material Design 3 Desktop Navigation Rail -->
  <nav class="m3-nav-rail" aria-label="Primary Navigation Rail">
    <!-- Room for the macOS traffic lights; dragging here moves the window. -->
    <div class="rail-titlebar" data-tauri-drag-region aria-hidden="true"></div>
    <div class="rail-top">
      <button
        type="button"
        class="md-icon-btn rail-menu-btn"
        title={collapsed ? 'Expand history drawer' : 'Collapse history drawer'}
        aria-label={collapsed ? 'Expand history drawer' : 'Collapse history drawer'}
        aria-expanded={!collapsed}
        onclick={onToggleCollapse}
      >
        <svg viewBox="0 0 24 24" width="20" height="20" fill="none" aria-hidden="true">
          <path
            d="M4 7h16M4 12h16M4 17h16"
            stroke="currentColor"
            stroke-width="1.9"
            stroke-linecap="round"
          />
        </svg>
      </button>

      <!-- M3 FAB: New Consultation -->
      <button
        type="button"
        class="md-fab rail-fab"
        title="New Consultation"
        aria-label="Start new health consultation"
        {disabled}
        onclick={onNewConversation}
      >
        <svg viewBox="0 0 24 24" width="24" height="24" fill="none" aria-hidden="true">
          <path
            d="M12 5v14M5 12h14"
            stroke="currentColor"
            stroke-width="2.2"
            stroke-linecap="round"
          />
        </svg>
      </button>
    </div>

    <div class="rail-destinations">
      <button
        type="button"
        class="rail-item"
        class:active={!xaiPanelOpen}
        aria-current={!xaiPanelOpen ? 'page' : undefined}
        onclick={handleConsultationsRailClick}
      >
        <span class="rail-pill" aria-hidden="true">
          <svg viewBox="0 0 24 24" width="20" height="20" fill="none">
            <path
              d="M4.5 6.5A2.5 2.5 0 0 1 7 4h10a2.5 2.5 0 0 1 2.5 2.5v7A2.5 2.5 0 0 1 17 16H9.8l-3.8 3.2A.6.6 0 0 1 5 18.7V16a2.5 2.5 0 0 1-.5-1.5v-8Z"
              stroke="currentColor"
              stroke-width="1.8"
              stroke-linejoin="round"
            />
            <path d="M9 9.5h6M9 12.5h4" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" />
          </svg>
        </span>
        <span class="rail-label">Consults</span>
      </button>

      <button
        type="button"
        class="rail-item"
        class:active={xaiPanelOpen}
        aria-pressed={xaiPanelOpen}
        title="Toggle XAI Evidence Policy & HCAI Transparency Sheet"
        onclick={() => onToggleXaiPanel?.()}
      >
        <span class="rail-pill" aria-hidden="true">
          <svg viewBox="0 0 24 24" width="20" height="20" fill="none">
            <path
              d="M5 4.5h9.5L19 9v10.5a1 1 0 0 1-1 1H6a1 1 0 0 1-1-1v-14a1 1 0 0 1 1-1Z"
              stroke="currentColor"
              stroke-width="1.8"
              stroke-linejoin="round"
            />
            <path d="M14 4.5V9h5" stroke="currentColor" stroke-width="1.8" stroke-linejoin="round" />
            <path d="M8.5 13l2 2 4.5-4.5" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" />
          </svg>
        </span>
        <span class="rail-label">Evidence XAI</span>
      </button>

      <button
        type="button"
        class="rail-item"
        title="Privacy, Terms & AES-256-GCM Local Vault Charter"
        onclick={() => onOpenPrivacy?.()}
      >
        <span class="rail-pill" aria-hidden="true">
          <svg viewBox="0 0 24 24" width="20" height="20" fill="none">
            <path
              d="M12 3L5 6v5.2c0 4.6 3 8.8 7 10.3 4-1.5 7-5.7 7-10.3V6l-7-3Z"
              stroke="currentColor"
              stroke-width="1.8"
              stroke-linejoin="round"
            />
            <path d="M12 8.5v5M9.5 11h5" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" />
          </svg>
        </span>
        <span class="rail-label">Local Vault</span>
      </button>
    </div>

    <div class="rail-bottom" title="AES-256-GCM Local Encryption Active — Zero Telemetry">
      <span class="vault-status-dot" aria-hidden="true"></span>
      <span class="rail-vault-tag">LOCAL</span>
    </div>
  </nav>

  <!-- Collapsible Material Design 3 Navigation Drawer -->
  {#if !collapsed}
    <aside
      class="m3-nav-drawer"
      aria-label="Consultations History Drawer"
      transition:slide={{ axis: 'x', duration: 320, easing: cubicOut }}
    >
      <div class="drawer-header" data-tauri-drag-region>
        <div class="brand-lockup">
          <div class="brand-badge" aria-hidden="true">
            <svg viewBox="0 0 24 24" width="18" height="18" fill="none">
              <path
                d="M12 2.5L4.5 5.8v5.5c0 5.1 3.2 9.8 7.5 11.2 4.3-1.4 7.5-6.1 7.5-11.2V5.8L12 2.5z"
                stroke="currentColor"
                stroke-width="1.9"
                style="fill: color-mix(in srgb, var(--md-sys-color-primary) 14%, transparent)"
              />
              <path
                d="M12 8.2v7.6M8.2 12h7.6"
                stroke="currentColor"
                stroke-width="2"
                stroke-linecap="round"
              />
            </svg>
          </div>
          <div class="brand-copy">
            <span class="brand-name">KonsultasiDokterAI</span>
            <span class="brand-sub">Clinical Health Studio</span>
          </div>
        </div>
      </div>

      {#if conversations.length > 0}
        <div class="m3-search-field">
          <svg viewBox="0 0 20 20" width="15" height="15" fill="none" aria-hidden="true">
            <circle cx="9" cy="9" r="5.5" stroke="currentColor" stroke-width="1.7" />
            <path d="m13.3 13.3 3.2 3.2" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" />
          </svg>
          <input
            type="search"
            placeholder="Search consultations…"
            aria-label="Filter consultations"
            bind:value={filterQuery}
          />
        </div>
      {/if}

      <div class="drawer-section-bar">
        <span class="section-heading">Encrypted History</span>
        <span class="count-chip">{conversations.length}</span>
      </div>

      <div class="conv-scroll">
        {#if filteredConversations.length === 0}
          <div class="empty-history">
            <p class="empty-title">
              {conversations.length === 0 ? 'No consultations yet' : 'No matching threads'}
            </p>
            <p class="empty-desc">
              Use <strong>+</strong> or drop a lab PDF/scan to start an AES-256-GCM encrypted thread.
            </p>
          </div>
        {:else}
          <ul class="conv-list">
            {#each filteredConversations as item (item.id)}
              {@const isActive = item.id === activeConversationId}
              <li
                class="m3-drawer-item"
                class:active={isActive}
                class:confirming={confirmingDeleteId === item.id}
              >
                {#if confirmingDeleteId === item.id}
                  <div
                    class="delete-confirm"
                    role="group"
                    aria-label={`Confirm deleting ${item.title || 'consultation'}`}
                  >
                    <span class="delete-confirm-text">Delete permanently?</span>
                    <button
                      type="button"
                      class="confirm-delete-btn"
                      {disabled}
                      onclick={() => {
                        confirmingDeleteId = null;
                        onDeleteConversation(item.id);
                      }}
                    >
                      Delete
                    </button>
                    <button
                      type="button"
                      class="cancel-delete-btn"
                      onclick={() => (confirmingDeleteId = null)}
                    >
                      Keep
                    </button>
                  </div>
                {:else}
                <button
                  type="button"
                  class="conv-select-btn"
                  {disabled}
                  onclick={() => onSelectConversation(item.id)}
                >
                  <span class="conv-title">{item.title || 'New Consultation'}</span>
                  <span class="conv-meta">
                    <span>{item.messageCount} {item.messageCount === 1 ? 'msg' : 'msgs'}</span>
                    {#if formatProviderLabel(item.lastProvider)}
                      <span class="dot">·</span>
                      <span class="provider-tag">{formatProviderLabel(item.lastProvider)}</span>
                    {/if}
                    {#if formatRelativeTime(item.updatedAt)}
                      <span class="dot">·</span>
                      <span>{formatRelativeTime(item.updatedAt)}</span>
                    {/if}
                  </span>
                </button>
                <button
                  type="button"
                  class="conv-delete-btn"
                  title="Delete consultation"
                  aria-label={`Delete ${item.title || 'consultation'}`}
                  {disabled}
                  onclick={(e) => {
                    e.stopPropagation();
                    confirmingDeleteId = item.id;
                  }}
                >
                  <svg viewBox="0 0 16 16" width="13" height="13" fill="none">
                    <path
                      d="M3.5 4.5h9M6 4.5V3.2c0-.4.3-.7.7-.7h2.6c.4 0 .7.3.7.7v1.3M5 4.5l.5 8.3c0 .4.4.7.8.7h3.4c.4 0 .8-.3.8-.7l.5-8.3"
                      stroke="currentColor"
                      stroke-width="1.35"
                      stroke-linecap="round"
                    />
                  </svg>
                </button>
                {/if}
              </li>
            {/each}
          </ul>
        {/if}
      </div>

      <div class="vault-card">
        <div class="vault-card-row">
          <span class="vault-status-dot" aria-hidden="true"></span>
          <strong>AES-256-GCM Local Vault</strong>
        </div>
        <p>
          SQLite records encrypted on-device. Local PDF, DOCX &amp; macOS Vision OCR with zero telemetry.
        </p>
      </div>
    </aside>
  {/if}
</div>

<style>
  .m3-nav-shell {
    display: flex;
    height: 100%;
    flex-shrink: 0;
    background: var(--md-sys-color-surface-container-low);
  }

  /* ==========================================================================
     M3 Navigation Rail (78px)
     ========================================================================== */
  .rail-titlebar {
    display: none;
  }

  /* macOS: rail and drawer sit on the window's translucent sidebar material. */
  :global(html.tauri-macos) .m3-nav-shell,
  :global(html.tauri-macos) .m3-nav-rail,
  :global(html.tauri-macos) .m3-nav-drawer {
    background: transparent;
  }

  :global(html.tauri-macos) .m3-nav-rail {
    position: relative;
    padding-top: 52px;
  }

  :global(html.tauri-macos) .rail-titlebar {
    display: block;
    position: absolute;
    inset: 0 0 auto 0;
    height: 46px;
  }

  :global(html.tauri-macos) .drawer-header {
    padding-top: 22px;
  }

  /* Flush with the rail, like a Finder or Mail sidebar, instead of a floating card. */
  :global(html.tauri-macos) .m3-nav-drawer {
    margin: 0;
    border: 0;
    border-radius: 0;
  }

  :global(html.tauri-macos) .vault-card,
  :global(html.tauri-macos) .m3-search-field {
    background: var(--md-sys-color-surface-tint-glass);
  }

  .m3-nav-rail {
    width: 78px;
    flex-shrink: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    padding: 12px 6px 14px;
    gap: 14px;
    background: var(--md-sys-color-surface-container-low);
  }

  .rail-top {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 12px;
  }

  .rail-menu-btn {
    width: 40px;
    height: 40px;
  }

  .rail-fab {
    width: 56px;
    height: 56px;
    border-radius: var(--md-sys-shape-corner-large);
  }

  .rail-destinations {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 12px;
    width: 100%;
    margin-top: 6px;
    flex: 1;
  }

  .rail-item {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
    width: 100%;
    border: none;
    background: transparent;
    padding: 2px 0;
    color: var(--md-sys-color-on-surface-variant);
    transition: color var(--md-sys-motion-duration-short) var(--md-sys-motion-easing-standard);
  }

  .rail-pill {
    width: 56px;
    height: 32px;
    border-radius: var(--md-sys-shape-corner-full);
    display: flex;
    align-items: center;
    justify-content: center;
    background: transparent;
    transition:
      background-color var(--md-sys-motion-duration-short) var(--md-sys-motion-easing-standard),
      color var(--md-sys-motion-duration-short) var(--md-sys-motion-easing-standard);
  }

  .rail-item:hover .rail-pill {
    background: color-mix(in srgb, var(--md-sys-color-on-surface) 8%, transparent);
    color: var(--md-sys-color-on-surface);
  }

  .rail-item.active .rail-pill {
    background: var(--md-sys-color-secondary-container);
    color: var(--md-sys-color-on-secondary-container);
  }

  .rail-label {
    font-size: 0.69rem;
    font-weight: 600;
    letter-spacing: 0.01em;
    line-height: 1.15;
    text-align: center;
  }

  .rail-item.active .rail-label {
    color: var(--md-sys-color-on-surface);
    font-weight: 700;
  }

  .rail-bottom {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
    padding: 6px 0 2px;
  }

  .rail-vault-tag {
    font-size: 0.62rem;
    font-weight: 700;
    letter-spacing: 0.08em;
    color: var(--md-sys-color-on-surface-variant);
  }

  /* ==========================================================================
     M3 Collapsible Desktop Navigation Drawer (260px rounded panel)
     ========================================================================== */
  .m3-nav-drawer {
    width: 260px;
    flex-shrink: 0;
    margin: 10px 0;
    border-radius: var(--md-sys-shape-corner-large);
    background: var(--md-sys-color-surface-container-lowest);
    border: 1px solid var(--md-sys-color-outline-variant);
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }

  .drawer-header {
    padding: 16px 14px 12px;
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  .brand-lockup {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
  }

  .brand-badge {
    width: 34px;
    height: 34px;
    border-radius: var(--md-sys-shape-corner-medium);
    background: var(--md-sys-color-primary-container);
    color: var(--md-sys-color-on-primary-container);
    display: flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }

  .brand-copy {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .brand-name {
    font-size: 0.96rem;
    font-weight: 700;
    color: var(--md-sys-color-on-surface);
    line-height: 1.2;
    letter-spacing: -0.01em;
  }

  .brand-sub {
    font-size: 0.72rem;
    color: var(--md-sys-color-on-surface-variant);
    font-weight: 500;
  }

  .m3-search-field {
    margin: 0 12px 10px;
    padding: 0 12px;
    height: 36px;
    border-radius: var(--md-sys-shape-corner-full);
    background: var(--md-sys-color-surface-container-low);
    border: 1px solid transparent;
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--md-sys-color-on-surface-variant);
    transition:
      border-color var(--md-sys-motion-duration-short) var(--md-sys-motion-easing-standard),
      background-color var(--md-sys-motion-duration-short) var(--md-sys-motion-easing-standard);
  }

  .m3-search-field:focus-within {
    border-color: var(--md-sys-color-primary);
    background: var(--md-sys-color-surface-container-lowest);
  }

  .m3-search-field input {
    flex: 1;
    min-width: 0;
    border: none;
    background: transparent;
    outline: none;
    font-size: 0.81rem;
    color: var(--md-sys-color-on-surface);
  }

  .drawer-section-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 4px 16px 6px;
  }

  .section-heading {
    font-size: 0.7rem;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.07em;
    color: var(--md-sys-color-on-surface-variant);
  }

  .count-chip {
    font-size: 0.69rem;
    font-weight: 700;
    padding: 1px 7px;
    border-radius: var(--md-sys-shape-corner-full);
    background: var(--md-sys-color-surface-container);
    color: var(--md-sys-color-on-surface-variant);
  }

  .conv-scroll {
    flex: 1;
    overflow-y: auto;
    padding: 2px 10px 10px;
    display: flex;
    flex-direction: column;
  }

  .empty-history {
    margin: 6px 4px;
    padding: 14px;
    border-radius: var(--md-sys-shape-corner-large);
    background: var(--md-sys-color-surface-container-low);
  }

  .empty-title {
    margin: 0 0 4px;
    font-size: 0.83rem;
    font-weight: 600;
    color: var(--md-sys-color-on-surface);
  }

  .empty-desc {
    margin: 0;
    font-size: 0.75rem;
    color: var(--md-sys-color-on-surface-variant);
    line-height: 1.45;
  }

  .conv-list > li {
    animation: md-enter-up var(--md-sys-motion-duration-medium4)
      var(--md-sys-motion-easing-emphasized-decelerate) both;
  }

  .conv-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  .m3-drawer-item {
    display: flex;
    align-items: center;
    border-radius: var(--md-sys-shape-corner-full);
    background: transparent;
    transition: background-color var(--md-sys-motion-duration-short) var(--md-sys-motion-easing-standard);
  }

  .m3-drawer-item:hover {
    background: var(--md-sys-color-surface-container-low);
  }

  .m3-drawer-item.active {
    background: var(--md-sys-color-secondary-container);
  }

  .conv-select-btn {
    flex: 1;
    min-width: 0;
    border: none;
    background: transparent;
    padding: 9px 8px 9px 14px;
    text-align: left;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .conv-title {
    font-size: 0.83rem;
    font-weight: 600;
    color: var(--md-sys-color-on-surface);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .m3-drawer-item.active .conv-title {
    color: var(--md-sys-color-on-secondary-container);
    font-weight: 700;
  }

  .conv-meta {
    display: flex;
    align-items: center;
    gap: 4px;
    font-size: 0.7rem;
    color: var(--md-sys-color-on-surface-variant);
    white-space: nowrap;
    overflow: hidden;
  }

  .provider-tag {
    color: var(--md-sys-color-primary);
    font-weight: 600;
  }

  .conv-delete-btn {
    width: 28px;
    height: 28px;
    margin-right: 6px;
    border: none;
    border-radius: var(--md-sys-shape-corner-full);
    background: transparent;
    color: var(--md-sys-color-on-surface-variant);
    display: flex;
    align-items: center;
    justify-content: center;
    opacity: 0;
    transition:
      opacity var(--md-sys-motion-duration-short) var(--md-sys-motion-easing-standard),
      background-color var(--md-sys-motion-duration-short) var(--md-sys-motion-easing-standard),
      color var(--md-sys-motion-duration-short) var(--md-sys-motion-easing-standard);
    flex-shrink: 0;
  }

  .m3-drawer-item:hover .conv-delete-btn,
  .m3-drawer-item.active .conv-delete-btn,
  .conv-delete-btn:focus-visible {
    opacity: 1;
  }

  .conv-delete-btn:hover:not(:disabled) {
    background: var(--md-sys-color-error-container);
    color: var(--md-sys-color-on-error-container);
  }

  .m3-drawer-item.confirming,
  .m3-drawer-item.confirming:hover {
    background: var(--md-sys-color-error-container);
  }

  .delete-confirm {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 7px 8px 7px 14px;
    min-height: 48px;
  }

  .delete-confirm-text {
    flex: 1;
    min-width: 0;
    font-size: 0.8rem;
    font-weight: 600;
    color: var(--md-sys-color-on-error-container);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .confirm-delete-btn,
  .cancel-delete-btn {
    height: 28px;
    padding: 0 11px;
    border-radius: var(--md-sys-shape-corner-full);
    font-size: 0.76rem;
    font-weight: 700;
    flex-shrink: 0;
  }

  .confirm-delete-btn {
    border: none;
    background: var(--md-sys-color-error);
    color: var(--md-sys-color-on-error);
  }

  .cancel-delete-btn {
    border: 1px solid var(--md-sys-color-on-error-container);
    background: transparent;
    color: var(--md-sys-color-on-error-container);
  }

  .vault-card {
    margin: 8px 10px 10px;
    padding: 11px 12px;
    border-radius: var(--md-sys-shape-corner-medium);
    background: var(--md-sys-color-surface-container-low);
    font-size: 0.73rem;
    color: var(--md-sys-color-on-surface-variant);
  }

  .vault-card-row {
    display: flex;
    align-items: center;
    gap: 7px;
    margin-bottom: 4px;
    color: var(--md-sys-color-on-surface);
    font-size: 0.76rem;
  }

  .vault-status-dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--md-sys-color-success);
    box-shadow: 0 0 0 3px var(--md-sys-color-success-container);
    flex-shrink: 0;
  }

  .vault-card p {
    margin: 0;
    line-height: 1.42;
    color: var(--md-sys-color-on-surface-variant);
  }

  @media (max-width: 960px) {
    .m3-nav-drawer {
      width: 228px;
    }
  }
</style>
