<script lang="ts">
  import { SETTINGS_LIMITS, type CursorStyle, type SettingsChoices } from '../../lib/ipc/settings'
  import { settings } from '../../lib/stores/settings.svelte'
  import Segmented from '../../lib/ui/Segmented.svelte'
  import Select from '../../lib/ui/Select.svelte'
  import Stepper from '../../lib/ui/Stepper.svelte'
  import Switch from '../../lib/ui/Switch.svelte'
  import { fontOptions, scrollbackOptions } from './options'
  import SettingRow from './SettingRow.svelte'

  let { choices }: { choices: SettingsChoices | null } = $props()

  const CURSORS: { value: CursorStyle; label: string }[] = [
    { value: 'block', label: 'Block' },
    { value: 'bar', label: 'Bar' },
    { value: 'underline', label: 'Underline' },
  ]

  const terminal = $derived(settings.value.terminal)
</script>

<SettingRow label="Font size" hint="Terminal, file list and viewer">
  <Stepper
    label="Font size"
    value={terminal.fontSize}
    min={SETTINGS_LIMITS.fontSizeMin}
    max={SETTINGS_LIMITS.fontSizeMax}
    onchange={(size) => void settings.set('terminal.fontSize', size)}
  />
</SettingRow>
<SettingRow label="Font" hint="Monospace fonts installed on this computer">
  <Select
    label="Font"
    options={fontOptions(choices?.fonts ?? [], terminal.fontFamily)}
    value={terminal.fontFamily}
    onchange={(font) => void settings.set('terminal.fontFamily', font)}
  />
</SettingRow>
<SettingRow label="Cursor style" hint="How the cursor looks in the terminal">
  <Segmented
    inline
    label="Cursor style"
    options={CURSORS}
    value={terminal.cursorStyle}
    onchange={(style) => void settings.set('terminal.cursorStyle', style)}
  />
</SettingRow>
<SettingRow label="History" hint="How many lines each tab keeps for scrolling back">
  <Select
    label="History"
    options={scrollbackOptions(terminal.scrollback)}
    value={terminal.scrollback}
    onchange={(lines) => void settings.set('terminal.scrollback', lines)}
  />
</SettingRow>
<SettingRow
  label="Draw with the graphics card"
  hint="Faster. Turn it off if text in the terminal looks broken"
>
  <Switch
    label="Draw with the graphics card"
    checked={terminal.gpu}
    onchange={(on) => void settings.set('terminal.gpu', on)}
  />
</SettingRow>
<SettingRow
  label="Warn before pasting many lines"
  hint="Only at a plain shell prompt, never inside claude or codex"
>
  <Switch
    label="Warn before pasting many lines"
    checked={terminal.pasteWarning}
    onchange={(on) => void settings.set('terminal.pasteWarning', on)}
  />
</SettingRow>
