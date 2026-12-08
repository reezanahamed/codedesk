<script lang="ts">
  import { settings } from '../../lib/stores/settings.svelte'
  import Switch from '../../lib/ui/Switch.svelte'
  import SettingRow from './SettingRow.svelte'

  const notifications = $derived(settings.value.notifications)
</script>

<SettingRow label="Popup when an agent needs you" hint="Shown inside the app, bottom right">
  <Switch
    label="Popup when an agent needs you"
    checked={notifications.popup}
    onchange={(on) => void settings.set('notifications.popup', on)}
  />
</SettingRow>
<SettingRow label="System notification" hint="When the app is in the background">
  <Switch
    label="System notification"
    checked={notifications.system}
    onchange={(on) => void settings.set('notifications.system', on)}
  />
</SettingRow>
<SettingRow label="Sound" hint="Play a short sound with the notification">
  <Switch
    label="Sound"
    checked={notifications.sound}
    onchange={(on) => void settings.set('notifications.sound', on)}
  />
</SettingRow>
