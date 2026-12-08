<script lang="ts">
  import type { SettingsChoices } from '../../lib/ipc/settings'
  import { settings } from '../../lib/stores/settings.svelte'
  import Select from '../../lib/ui/Select.svelte'
  import Switch from '../../lib/ui/Switch.svelte'
  import { shellOptions, shellsHint } from './options'
  import SettingRow from './SettingRow.svelte'

  let { choices }: { choices: SettingsChoices | null } = $props()

  const shell = $derived(settings.value.shell)
</script>

<SettingRow label="Default shell" hint={shellsHint(choices)}>
  <Select
    label="Default shell"
    options={shellOptions(choices, shell.defaultShell)}
    value={shell.defaultShell}
    onchange={(path) => void settings.set('shell.defaultShell', path)}
  />
</SettingRow>
<SettingRow
  label="New tab opens in the current folder"
  hint="Plain + uses the folder of the tab you are in"
>
  <Switch
    label="New tab opens in the current folder"
    checked={shell.newTabSameFolder}
    onchange={(on) => void settings.set('shell.newTabSameFolder', on)}
  />
</SettingRow>
