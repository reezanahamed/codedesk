/** Sections of the Settings page, in order (ui-spec §5.12). */
export const SETTINGS_SECTIONS = [
  { id: 'terminal', title: 'Terminal' },
  { id: 'shell', title: 'Shell' },
  { id: 'notifications', title: 'Notifications' },
  { id: 'agents', title: 'Agents' },
  { id: 'ssh', title: 'SSH' },
  { id: 'look', title: 'Look' },
] as const

export type SettingsSectionId = (typeof SETTINGS_SECTIONS)[number]['id']
