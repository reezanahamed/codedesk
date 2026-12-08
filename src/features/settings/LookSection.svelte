<script lang="ts">
  import { settings } from '../../lib/stores/settings.svelte'
  import { ACCENT_LABELS, ACCENT_PRESETS, cssVar } from '../../lib/theme/theme'
  import Swatches from '../../lib/ui/Swatches.svelte'
  import SettingRow from './SettingRow.svelte'

  const ACCENTS = ACCENT_PRESETS.map((preset) => ({
    value: preset,
    label: ACCENT_LABELS[preset],
    color: cssVar(`accent-${preset}`),
  }))
</script>

<SettingRow label="Accent color" hint="Light theme and more themes come in version 2">
  <Swatches
    label="Accent color"
    options={ACCENTS}
    value={settings.value.look.accent}
    onchange={(accent) => void settings.set('look.accent', accent)}
  />
</SettingRow>
