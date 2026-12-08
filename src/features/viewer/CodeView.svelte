<script lang="ts">
  import { onMount } from 'svelte'
  import type { ViewedFile } from '../../lib/stores/viewer.svelte'
  import FindBar from '../../lib/ui/FindBar.svelte'
  import BinaryView from './BinaryView.svelte'
  import { loadCodeEditor } from './load-code-editor'
  import type { FindDirection, FindResults } from '../../lib/ui/types'
  import type { CodeEditor } from './code-editor'

  // Text of a file with line numbers, syntax colors and find (Ctrl+F). Mounted
  // once per opened file; a live reload only changes `text`.
  interface Props {
    file: ViewedFile
    text: string
  }

  let { file, text }: Props = $props()

  let host = $state<HTMLDivElement>()
  let editor = $state.raw<CodeEditor | null>(null)
  let findOpen = $state(false)
  let findBar = $state<ReturnType<typeof FindBar>>()
  let results = $state<FindResults | null>(null)
  let failed = $state(false)

  onMount(() => {
    let view: CodeEditor | null = null
    let unmounted = false
    void loadCodeEditor()
      .then(({ CodeEditor }) => {
        if (unmounted || !host) return
        view = new CodeEditor(host, {
          path: file.path,
          text,
          topLine: file.topLine,
          onTopLine: (line) => (file.topLine = line),
        })
        editor = view
      })
      .catch(() => {
        if (!unmounted) failed = true
      })
    return () => {
      unmounted = true
      view?.destroy()
    }
  })

  $effect(() => {
    // A reload changes the matches: the find bar shows the new counts.
    const found = editor?.setText(text)
    if (found) results = found
  })

  $effect(() => {
    if (!editor || !file.goTo) return
    editor.goTo(file.goTo)
    file.goTo = null
  })

  /** Ctrl+F anywhere in the viewer. */
  export function openFind(): void {
    if (findOpen) findBar?.focus()
    else findOpen = true
  }

  function find(term: string, direction: FindDirection): void {
    results = editor?.find(term, direction) ?? null
  }

  function closeFind(): void {
    findOpen = false
    results = null
    editor?.clearFind()
    editor?.focus()
  }
</script>

{#if failed}
  <BinaryView {file} title="The code view couldn't load" />
{:else}
  <div class="code">
    <div class="host" class:with-find={findOpen} bind:this={host}></div>
    {#if findOpen}
      <FindBar
        bind:this={findBar}
        label="Find in file"
        {results}
        onfind={find}
        onclose={closeFind}
      />
    {/if}
  </div>
{/if}

<style>
  .code {
    position: relative;
    flex: 1;
    min-height: 0;
  }
  .host {
    position: absolute;
    inset: 0;
  }
  /* The find bar floats over the top: move the code down so it hides no match. */
  .with-find {
    top: calc(var(--button-height-sm) + 2 * var(--space-14));
  }
</style>
