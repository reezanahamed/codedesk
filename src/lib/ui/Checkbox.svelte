<script lang="ts">
  interface Props {
    label: string
    checked: boolean
  }

  let { label, checked = $bindable() }: Props = $props()
</script>

<label>
  <input type="checkbox" bind:checked />
  {label}
</label>

<style>
  label {
    display: flex;
    align-items: center;
    gap: var(--space-8);
    color: var(--text);
    font-size: var(--ui-font-size);
  }
  input {
    width: var(--icon-md);
    height: var(--icon-md);
    margin: 0;
    accent-color: var(--accent);
  }
</style>
