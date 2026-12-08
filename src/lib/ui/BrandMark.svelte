<script lang="ts">
  // The CodeDesk mark (13.3): the app icon's window with its agent dots, in the
  // theme's colors (the first dot follows the accent setting). Decoration only:
  // the name is always written next to it.
  interface Props {
    size?: 'sm' | 'lg'
  }

  let { size = 'sm' }: Props = $props()
</script>

<svg class="mark {size}" viewBox="9 13 46 38" aria-hidden="true">
  <rect class="frame" x="11" y="15" width="42" height="34" rx="6" />
  <circle class="working" cx="22" cy="32" r="4.5" />
  <circle class="needs" cx="32" cy="32" r="4.5" />
  <circle class="done" cx="42" cy="32" r="4.5" />
</svg>

<style>
  .mark {
    flex-shrink: 0;
  }
  .sm {
    width: var(--brand-mark-size-sm);
  }
  .lg {
    width: var(--brand-mark-size-lg);
  }
  .frame {
    fill: none;
    stroke: var(--text);
    stroke-width: 3.5;
  }
  .working {
    fill: var(--accent);
  }
  .needs {
    fill: var(--warning);
  }
  .done {
    fill: var(--text-dim);
  }
</style>
