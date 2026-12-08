<script lang="ts">
  import { onMount, untrack } from 'svelte'
  import AppLayout from './features/shell-layout/AppLayout.svelte'
  import { warmUpCodeEditor } from './features/viewer/load-code-editor'
  import { VIEWER_PRELOAD_DELAY_MS } from './lib/constants'
  import { registerAppCommands } from './lib/commands/app-commands'
  import { commands } from './lib/commands/registry'
  import { onAgentNotFound, onAgentOpen, onAgentState } from './lib/ipc/agents'
  import { onFsChanged } from './lib/ipc/fs'
  import { onGitStatus } from './lib/ipc/git'
  import { onPtyForeground } from './lib/ipc/pty'
  import { onSettingsChanged } from './lib/ipc/settings'
  import type { AppError } from './lib/ipc/types'
  import { onSshQuestion, onSshQuestionClosed, onSshState } from './lib/ipc/ssh'
  import { closeWindow, onWindowCloseRequested } from './lib/ipc/window'
  import { closeApp } from './lib/stores/close-app.svelte'
  import { tabRestore } from './lib/stores/tab-restore.svelte'
  import { onUsageSessions, onUsageUpdated } from './lib/ipc/usage'
  import { activeTerminal } from './lib/stores/active-terminal.svelte'
  import { agents } from './lib/stores/agents.svelte'
  import { files } from './lib/stores/files.svelte'
  import { folders } from './lib/stores/folders.svelte'
  import { layout } from './lib/stores/layout.svelte'
  import { serverFolders } from './lib/stores/server-folders.svelte'
  import { settings } from './lib/stores/settings.svelte'
  import { textSize } from './lib/stores/text-size.svelte'
  import { applyTextSizes } from './lib/theme/text-size'
  import { applyAccent } from './lib/theme/theme'
  import { SETTINGS_WARNING_TITLE } from './lib/stores/settings-warnings'
  import { ssh } from './lib/stores/ssh.svelte'
  import { tabActions } from './lib/stores/tab-actions.svelte'
  import { tabFolder, tabs } from './lib/stores/tabs.svelte'
  import { toasts } from './lib/stores/toasts.svelte'
  import { sessionInfo } from './lib/stores/session-info.svelte'
  import { usage } from './lib/stores/usage.svelte'
  import { updates } from './lib/stores/updates.svelte'
  import { viewer } from './lib/stores/viewer.svelte'

  const showError = (title: string, error: AppError) => toasts.error(title, error)

  // Shortcuts are registered at startup (before first render, so tooltips can show them).
  const unregister = registerAppCommands(commands, {
    layout,
    terminal: activeTerminal,
    tabs,
    tabActions,
    quit: () =>
      void closeWindow().catch((error: AppError) => showError("Couldn't close the app", error)),
  })

  layout.onSaveError = (error: AppError) => showError("Couldn't save the layout", error)
  folders.onError = showError
  tabActions.onError = showError
  files.onError = showError
  agents.onError = showError
  ssh.onError = showError
  serverFolders.onError = showError
  usage.onError = showError
  sessionInfo.onError = showError
  settings.onError = showError
  closeApp.onError = showError
  closeApp.beforeClose = flushAll
  tabRestore.onError = showError
  settings.onWarnings = (detail) =>
    toasts.show({ kind: 'error', title: SETTINGS_WARNING_TITLE, detail })

  // Font size setting → terminal, file list and viewer sizes (CSS variables).
  $effect(() => applyTextSizes(textSize.sizes))
  // Settings → Look.
  $effect(() => applyAccent(settings.value.look.accent))

  // One file view (and watch) per folder that some tab shows.
  $effect(() => {
    const open = tabs.tabs.flatMap((tab) => tabFolder(tab) ?? [])
    untrack(() => {
      files.sync(open)
      viewer.sync(open)
    })
  })

  // Back in the app: git may have changed outside it (commit in another tool).
  function onWindowFocus() {
    agents.windowFocused = true
    const view = files.view(tabFolder(tabs.active))
    if (view) void files.refreshGit(view)
    const file = viewer.file(tabFolder(tabs.active))
    if (file) void viewer.refresh(file)
  }

  // The open tabs come back at the next start.
  $effect(() => tabRestore.track())

  // The folder of the tab you work in is the one the next start reopens.
  $effect(() => {
    const active = tabs.active
    if (active?.folder && !active.server) folders.rememberLast(active.folder)
  })

  // Capture phase: app shortcuts win before any focused element, incl. the terminal.
  function onkeydown(event: KeyboardEvent) {
    if (commands.handleKeydown(event)) {
      event.preventDefault()
      event.stopPropagation()
    }
  }

  async function start(): Promise<void> {
    const loadLayout = layout
      .load()
      .catch((error: AppError) => showError("Couldn't load the saved layout", error))
    try {
      await Promise.all([folders.load(), serverFolders.load()])
    } catch (error) {
      showError("Couldn't load recent folders", error as AppError)
    }
    await loadLayout
    if (!(await tabRestore.restore())) await tabActions.startup()
    // A failed load here is tried again by the first opened file.
    setTimeout(() => void warmUpCodeEditor().catch(() => {}), VIEWER_PRELOAD_DELAY_MS)
  }

  onMount(() => {
    const stops: (() => void)[] = []
    let unmounted = false
    // Listen until the app unmounts; a listener that starts after that stops at once.
    function subscribe(listening: Promise<() => void>, failure: string) {
      listening
        .then((stop) => {
          if (unmounted) stop()
          else stops.push(stop)
        })
        .catch((error: AppError) => showError(failure, error))
    }
    subscribe(
      onWindowCloseRequested(() => closeApp.request()),
      "The app won't warn before closing running agents",
    )
    subscribe(
      onSettingsChanged((snapshot) => settings.apply(snapshot)),
      "Changes in the settings file won't apply until a restart",
    )
    subscribe(
      onPtyForeground((change) => tabs.applyForeground(change)),
      "Tab labels won't update",
    )
    const agentFailure = "Agent states won't update"
    subscribe(
      onAgentState((change) => {
        agents.applyState(change)
        usage.applyAgentState(change)
      }),
      agentFailure,
    )
    subscribe(
      onAgentNotFound((found) => agents.applyNotFound(found)),
      agentFailure,
    )
    subscribe(
      onAgentOpen((sessionId) => agents.openSession(sessionId)),
      agentFailure,
    )
    subscribe(
      onFsChanged((change) => {
        files.applyFsChanged(change)
        const folder = files.folderOfWatch(change.watchId)
        if (folder) viewer.applyFsChanged(folder, change)
      }),
      "The file list won't update by itself",
    )
    subscribe(
      onGitStatus((change) => files.applyGitStatus(change)),
      "Git marks won't update by themselves",
    )
    subscribe(
      onUsageUpdated((changed) => usage.apply(changed)),
      "Usage limits won't update by themselves",
    )
    subscribe(
      onUsageSessions((infos) => sessionInfo.apply(infos)),
      "Model and context won't update by themselves",
    )
    const sshFailure = "Connections to servers won't work"
    subscribe(
      onSshState((info) => ssh.applyState(info)),
      sshFailure,
    )
    subscribe(
      onSshQuestion((question) => ssh.ask(question)),
      sshFailure,
    )
    subscribe(
      onSshQuestionClosed((id) => ssh.closeQuestion(id)),
      sshFailure,
    )
    void settings.load()
    void ssh.load()
    void usage.load()
    void sessionInfo.load()
    agents.windowFocused = document.hasFocus()
    void start()
    window.addEventListener('keydown', onkeydown, { capture: true })
    stops.push(updates.start())
    return () => {
      unmounted = true
      for (const stop of stops) stop()
      files.sync([])
      viewer.sync([])
      window.removeEventListener('keydown', onkeydown, { capture: true })
      layout.flush()
      folders.flush()
      tabRestore.flush()
      unregister()
    }
  })

  function flushAll() {
    layout.flush()
    folders.flush()
    tabRestore.flush()
  }
</script>

<svelte:window
  onbeforeunload={flushAll}
  onfocus={onWindowFocus}
  onblur={() => (agents.windowFocused = false)}
/>

<AppLayout />
