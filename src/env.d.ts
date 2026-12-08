/** Build-time settings read with `import.meta.env` (Vite, `VITE_` prefix). */
interface ImportMetaEnv {
  /**
   * Force the terminal drawing method for testing: `webgl` or `dom`.
   * Example: `VITE_TERMINAL_RENDERER=dom pnpm tauri dev`. Wins over the setting
   * Settings → Terminal → "Draw with the graphics card".
   */
  readonly VITE_TERMINAL_RENDERER?: string
}
