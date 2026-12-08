<script lang="ts">
  import { onMount } from 'svelte'
  import { appVersion } from '../../lib/ipc/app'
  import { settingsChoices, settingsOpenFile, type SettingsChoices } from '../../lib/ipc/settings'
  import type { AppError } from '../../lib/ipc/types'
  import { settings } from '../../lib/stores/settings.svelte'
  import Button from '../../lib/ui/Button.svelte'
  import { SETTINGS_SECTIONS, type SettingsSectionId } from './sections'
  import AgentsSection from './AgentsSection.svelte'
  import LookSection from './LookSection.svelte'
  import NotificationsSection from './NotificationsSection.svelte'
  import ShellSection from './ShellSection.svelte'
  import SshSection from './SshSection.svelte'
  import TerminalSection from './TerminalSection.svelte'

  // Screen 4 (ui-spec §5.12). Kept mounted while the tab is open, so the
  // section stays when you look at a terminal and come back.
  let section = $state<SettingsSectionId>('terminal')
  let choices = $state<SettingsChoices | null>(null)
  /** For bug reports (13.10): the version, at the bottom of the list. */
  let version = $state<string | null>(null)

  const title = $derived(SETTINGS_SECTIONS.find((item) => item.id === section)?.title ?? '')

  onMount(() => {
    settingsChoices()
      .then((found) => (choices = found))
      .catch((error: AppError) => settings.onError("Couldn't list fonts and shells", error))
    appVersion()
      .then((found) => (version = found))
      .catch(() => {
        // Only a label: not worth a popup.
      })
  })

  function openFile() {
    settingsOpenFile().catch((error: AppError) =>
      settings.onError("Couldn't open the settings file", error),
    )
  }
</script>

<div class="page">
  <nav class="sections" aria-label="Settings sections">
    <h1>Settings</h1>
    {#each SETTINGS_SECTIONS as item (item.id)}
      <button
        type="button"
        class:selected={item.id === section}
        aria-current={item.id === section ? 'page' : undefined}
        onclick={() => (section = item.id)}
      >
        {item.title}
      </button>
    {/each}
    {#if version}<span class="version">CodeDesk {version}</span>{/if}
  </nav>
  <section class="content" aria-label={title}>
    <header>
      <h2>{title}</h2>
      <div class="spacer"></div>
      <span class="note">Changes apply right away</span>
      <Button size="sm" onclick={openFile}>Open settings file</Button>
    </header>
    {#if section === 'terminal'}
      <TerminalSection {choices} />
    {:else if section === 'shell'}
      <ShellSection {choices} />
    {:else if section === 'notifications'}
      <NotificationsSection />
    {:else if section === 'agents'}
      <AgentsSection />
    {:else if section === 'ssh'}
      <SshSection />
    {:else}
      <LookSection />
    {/if}
  </section>
</div>

<style>
  .page {
    flex: 1;
    min-height: 0;
    display: flex;
    background: var(--bg-base);
  }
  .sections {
    flex-shrink: 0;
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    width: var(--settings-nav-width);
    padding: var(--space-18) var(--space-10);
    border-right: var(--border-width) solid var(--border);
  }
  .version {
    margin-top: auto;
    padding: 0 var(--space-10);
    color: var(--text-dim);
    font-size: var(--font-size-sm);
  }
  h1 {
    margin: 0;
    padding: 0 var(--space-10) var(--space-10);
    font-size: var(--settings-nav-title-font-size);
    font-weight: var(--font-weight-semibold);
  }
  .sections button {
    height: var(--control-lg);
    padding: 0 var(--space-10);
    border: 0;
    border-radius: var(--radius-md);
    background: transparent;
    color: var(--text-muted);
    text-align: left;
    cursor: pointer;
  }
  .sections button:hover {
    background: var(--bg-hover);
  }
  .sections .selected,
  .sections .selected:hover {
    background: var(--bg-selected);
    color: var(--text);
  }
  .sections button:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: calc(-1 * var(--focus-ring-width));
  }
  .content {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    padding: var(--space-22) var(--space-28);
    overflow-y: auto;
  }
  header {
    display: flex;
    align-items: center;
    gap: var(--space-12);
    padding-bottom: var(--space-8);
  }
  h2 {
    margin: 0;
    font-size: var(--settings-title-font-size);
    font-weight: var(--font-weight-semibold);
  }
  .spacer {
    flex: 1;
  }
  .note {
    color: var(--text-dim);
    font-size: var(--font-size-md);
  }
</style>
