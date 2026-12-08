<script lang="ts">
  import { onMount, untrack, type Snippet } from 'svelte'
  import { TERMINAL_RESIZE_DEBOUNCE_MS } from '../../lib/constants'
  import { copyText, pasteText } from '../../lib/ipc/clipboard'
  import { fsFindFiles } from '../../lib/ipc/fs'
  import { openExternalUrl } from '../../lib/ipc/opener'
  import type { PtyExit } from '../../lib/ipc/pty'
  import type { AppError, FolderRef } from '../../lib/ipc/types'
  import { activeTerminal, type TerminalActions } from '../../lib/stores/active-terminal.svelte'
  import { serverFolders } from '../../lib/stores/server-folders.svelte'
  import { settings } from '../../lib/stores/settings.svelte'
  import { ssh, type Connection } from '../../lib/stores/ssh.svelte'
  import { tabActions } from '../../lib/stores/tab-actions.svelte'
  import { tabFolder, tabs, type Tab } from '../../lib/stores/tabs.svelte'
  import { textSize } from '../../lib/stores/text-size.svelte'
  import { viewer } from '../../lib/stores/viewer.svelte'
  import { toasts } from '../../lib/stores/toasts.svelte'
  import { readToken } from '../../lib/theme/theme'
  import FindBar from '../../lib/ui/FindBar.svelte'
  import type { FindDirection, FindResults } from '../../lib/ui/types'
  import { expandHome } from '../../lib/utils/paths'
  import { debounce } from '../../lib/utils/debounce'
  import {
    exitMessage,
    LOST_MESSAGE,
    MOVED_MESSAGE,
    notKeptMessage,
    RECONNECTED_MESSAGE,
    reattachedMessage,
    START_FAILED_MESSAGE,
  } from './exit-message'
  import { cleanPaste, pasteNeedsWarning } from './paste'
  import NotInstalledBanner from './NotInstalledBanner.svelte'
  import RestoredBanner from './RestoredBanner.svelte'
  import PasteWarningDialog from './PasteWarningDialog.svelte'
  import {
    BACKEND_LABELS,
    rendererOverride,
    shouldAnnounceBackend,
  } from './renderer/renderer-choice'
  import type { FileLinks, TerminalRenderer } from './renderer/types'
  import { XtermRenderer } from './renderer/xterm-renderer'
  import { terminalLook } from './terminal-look'
  import { TerminalSession } from './terminal-session'

  /**
   * The terminal of one tab: renderer + shell session + copy/paste/find. Stays
   * mounted (just hidden) while another tab is active, so the shell and the
   * scrollback live on.
   */
  interface Props {
    tab: Tab
    /** The visible tab: gets focus, the size, and the copy/paste/find shortcuts. */
    active: boolean
    /** Bar over a server terminal without a connection. */
    offlineBar?: Snippet<[Tab, Connection]>
  }

  let { tab, active, offlineBar }: Props = $props()

  let host = $state<HTMLDivElement>()
  let findOpen = $state(false)
  let findBar = $state<ReturnType<typeof FindBar>>()
  let findResults = $state<FindResults | null>(null)
  let pendingPaste = $state<string | null>(null)

  let renderer: TerminalRenderer | null = null
  /** The renderer is open (set once, after the async `open`). */
  let ready = $state(false)
  let session: TerminalSession | null = null
  /** The shell ended; Enter starts a new one in the same view. */
  let exited = false
  /** An install / update runs only in the first session, not after a restart. */
  let setupStarted = false

  // Server tabs (workflow 08): a terminal needs a connection.
  const connection = $derived(ssh.connectionOf(tab))
  const offline = $derived(tab.location.kind === 'remote' && connection?.state.kind !== 'connected')
  /** A shell must start as soon as the server is connected. */
  let waiting = $state(false)
  /** `Connection.times` the last shell used: the news that a connection broke can come
   * after the end of its terminals. */
  let usedTimes = $state(0)
  /** The "helper kept this session" line is written once. */
  let reattachShown = false

  const reportError = (title: string, error: AppError) => toasts.error(title, error)

  function startSession(): void {
    if (!renderer) return
    if (offline) {
      waiting = true
      return
    }
    exited = false
    waiting = false
    usedTimes = connection?.times ?? 0
    const setup = setupStarted ? null : tab.setup
    const attach = tab.attach
    tab.attach = null
    if (attach && tab.server && tab.restored?.attached && !reattachShown) {
      reattachShown = true
      renderer.write(reattachedMessage(tab.server))
    }
    const helper = connection?.helper
    const keepRunning = helper?.kind === 'active'
    if (tab.server && !keepRunning) {
      renderer.write(notKeptMessage(helper?.kind === 'unavailable' ? helper.message : null))
    }
    const started = new TerminalSession(renderer, {
      location: tab.location,
      cwd: tab.folder,
      setup,
      keepRunning,
      attach,
      onStarted: (sessionId) => {
        // Only now: a start that failed runs the install again on Enter.
        setupStarted = true
        tabActions.sessionStarted(tab.id, sessionId, keepRunning)
      },
      onExit,
      onError: reportError,
    })
    session = started
    void started.start().then(() => {
      // A start can fail (a server refuses, a shell is gone): Enter tries again.
      // (`exited`: it ran and has ended already.)
      if (session === started && !started.running && !exited && !waiting) {
        exited = true
        renderer?.write(START_FAILED_MESSAGE)
      }
    })
  }

  $effect(() => {
    if (!ready || !waiting || offline || (connection?.times ?? 0) === usedTimes) return
    untrack(() => {
      if (usedTimes > 0 && !tab.attach) renderer?.write(RECONNECTED_MESSAGE)
      startSession()
    })
  })

  function onExit(exit: PtyExit): void {
    if (exit.lost) {
      waiting = true
      renderer?.write(LOST_MESSAGE)
      return
    }
    if (exit.moved) {
      tab.attach = exit.sessionId
      exited = true
      renderer?.write(MOVED_MESSAGE)
      return
    }
    // `exit` / Ctrl+D: the user is done with this tab (like most terminals).
    if (exit.code === 0 && !exit.signal) {
      tabs.close(tab.id)
      return
    }
    exited = true
    renderer?.write(exitMessage(exit))
  }

  function onData(data: string): void {
    if (waiting) return
    if (!exited) session?.input(data)
    else if (data === '\r') startSession()
  }

  /** Paste, or ask first for multi-line text at a plain shell prompt (ui-spec §5.15). */
  function requestPaste(pasted: string): void {
    const text = cleanPaste(pasted)
    if (!text || !renderer) return
    const warn = settings.value.terminal.pasteWarning
    if (pasteNeedsWarning(text, renderer.isBracketedPasteMode(), warn)) {
      pendingPaste = text
    } else {
      renderer.paste(text)
    }
  }

  function finishPaste(paste: boolean): void {
    const text = pendingPaste
    pendingPaste = null
    if (paste && text) renderer?.paste(text)
    renderer?.focus()
  }

  // Middle-click / context-menu paste land here; route them through the same check.
  function onNativePaste(event: ClipboardEvent): void {
    event.preventDefault()
    event.stopPropagation()
    requestPaste(event.clipboardData?.getData('text/plain') ?? '')
  }

  function find(term: string, direction: FindDirection): void {
    if (!renderer) return
    if (!term) {
      renderer.clearFind()
      findResults = null
    } else if (direction === 'previous') {
      renderer.findPrevious(term)
    } else {
      renderer.findNext(term, direction === 'typing')
    }
  }

  function closeFind(): void {
    findOpen = false
    findResults = null
    renderer?.clearFind()
    renderer?.focus()
  }

  /** `~` in printed paths: the home folder where the program runs. */
  function homeOf(folder: FolderRef): string | null {
    return serverFolders.homeAt(folder.location)
  }

  /**
   * File paths in the output open in the viewer (relative to the tab's folder).
   * Asks for the folder each time: a server tab gets its home folder later.
   */
  function fileLinks(): FileLinks {
    return {
      find: async (paths) => {
        const folder = tabFolder(tab)
        if (!folder) return paths.map(() => null)
        try {
          return await fsFindFiles(
            folder,
            paths.map((path) => expandHome(path, homeOf(folder))),
          )
        } catch {
          return paths.map(() => null) // Folder not open (yet): just no links.
        }
      },
      open: (path, line, column) => {
        const folder = tabFolder(tab)
        if (folder) void viewer.open(folder, path, line === null ? null : { line, column })
      },
    }
  }

  const actions: TerminalActions = {
    focus: () => renderer?.focus(),
    copy: () => {
      if (!renderer?.hasSelection()) return
      copyText(renderer.getSelection()).catch((e: AppError) => reportError("Couldn't copy", e))
    },
    paste: () => {
      pasteText()
        .then(requestPaste)
        .catch((e: AppError) => reportError("Couldn't paste", e))
    },
    find: () => {
      if (findOpen) findBar?.focus()
      else findOpen = true
    },
  }

  // Settings → Terminal apply to every terminal at once (also hidden ones).
  const look = $derived(
    terminalLook(settings.value.terminal, textSize.sizes, settings.value.look.accent),
  )
  $effect(() => {
    const next = look
    if (!ready) return
    untrack(() => {
      void renderer?.applyLook(next).then(() => {
        if (session) session.resize()
        else renderer?.fit()
      })
    })
  })

  // The visible tab takes the shortcuts and the keyboard focus, and re-fits in
  // case the window changed size while it was hidden.
  $effect(() => {
    if (!active || !ready) return
    const unset = activeTerminal.set(actions)
    const frame = requestAnimationFrame(() => {
      if (session) session.resize()
      else renderer?.fit()
      renderer?.focus()
    })
    return () => {
      cancelAnimationFrame(frame)
      unset()
    }
  })

  onMount(() => {
    let disposed = false
    const view = new XtermRenderer(
      {
        onData,
        onBinary: (data) => session?.inputBinary(data),
        onLink: (url) =>
          openExternalUrl(url).catch((e: AppError) => reportError("Couldn't open the link", e)),
        fileLinks: tab.folder === null && !tab.server ? undefined : fileLinks(),
        onAgentSignal: (signal) => session?.signal(signal),
        onFindResults: (results) => (findResults = results),
        onTitleChange: (title) => tabs.setTitle(tab.id, title),
        // Dev builds say which drawing method is active (for WebGL vs DOM tests),
        // once per change, not once per tab.
        onBackendChange: (backend) => {
          if (import.meta.env.DEV && shouldAnnounceBackend(backend)) {
            toasts.info(`Terminal drawing: ${BACKEND_LABELS[backend]}`)
          }
        },
      },
      readToken,
      untrack(() => look),
      rendererOverride(import.meta.env.VITE_TERMINAL_RENDERER),
    )
    renderer = view
    // Session.resize also re-fits; without a session just fit the renderer.
    const resize = debounce(
      () => (session ? session.resize() : view.fit()),
      TERMINAL_RESIZE_DEBOUNCE_MS,
    )
    // Also fires when a hidden tab is shown again (its size goes from 0 to real).
    const observer = new ResizeObserver(() => resize())

    void (async () => {
      if (!host) return
      await view.open(host)
      if (disposed) return
      observer.observe(host)
      startSession()
      ready = true
    })()

    return () => {
      disposed = true
      resize.cancel()
      observer.disconnect()
      session?.dispose()
      view.dispose()
      renderer = null
    }
  })
</script>

<div class="terminal" hidden={!active}>
  {#if tab.missingAgent}
    <NotInstalledBanner {tab} agent={tab.missingAgent} />
  {:else if tab.restored?.agent && !tab.restored.attached && tab.state === 'shell' && !tab.busy}
    <RestoredBanner {tab} agent={tab.restored.agent} />
  {/if}
  {#if connection && offline}
    {@render offlineBar?.(tab, connection)}
  {/if}
  <div class="screen" class:offline>
    <div class="host" bind:this={host} onpastecapture={onNativePaste}></div>
    {#if findOpen}
      <FindBar
        bind:this={findBar}
        label="Find in terminal"
        results={findResults}
        onfind={find}
        onclose={closeFind}
      />
    {/if}
  </div>
</div>

{#if pendingPaste !== null}
  <PasteWarningDialog
    text={pendingPaste}
    onpaste={() => finishPaste(true)}
    oncancel={() => finishPaste(false)}
  />
{/if}

<style>
  .terminal[hidden] {
    display: none;
  }
  .terminal {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    background: var(--bg-base);
  }
  .screen {
    position: relative;
    flex: 1;
    min-height: 0;
  }
  .offline {
    opacity: var(--offline-opacity);
  }
  .host {
    position: absolute;
    inset: 0;
    /* The fit addon takes this element's CSS width and height as the free space.
       With `border-box` (base.css) that includes the padding: too many rows and
       columns, drawn over the status bar. */
    box-sizing: content-box;
    padding: var(--terminal-padding-y) var(--terminal-padding-x);
  }
  /* xterm's own element must not add space; the host's padding is the margin. */
  .host :global(.xterm) {
    height: 100%;
  }
  /* xterm.css makes it black: a bar below the last row, where no whole row fits. */
  .host :global(.xterm .xterm-viewport) {
    background-color: transparent;
  }
</style>
