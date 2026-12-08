<script lang="ts">
  import type { GitMark } from './types'

  // M/A accent, D danger, U dim (ui-spec §5.3).

  const TITLES: Record<GitMark, string> = {
    M: 'modified',
    A: 'added',
    D: 'deleted',
    U: 'untracked',
  }

  interface Props {
    mark: GitMark
  }

  let { mark }: Props = $props()
</script>

<span class="badge mark-{mark}" title={TITLES[mark]} aria-label={TITLES[mark]}>{mark}</span>

<style>
  .badge {
    font-family: var(--font-mono);
    font-size: var(--font-size-code);
  }
  .mark-M,
  .mark-A {
    color: var(--accent);
  }
  .mark-D {
    color: var(--danger);
  }
  .mark-U {
    color: var(--text-dim);
  }
</style>
