import { readBaseTextSizes, scaleTextSizes, type TextSizes } from '../theme/text-size'
import { readTokenPx } from '../theme/theme'
import { settings, type SettingsStore } from './settings.svelte'

/** Text sizes of the terminal, file list and viewer for the font size setting. */
export class TextSizeStore {
  #settings: SettingsStore
  #base: TextSizes | null = null

  constructor(settingsStore: SettingsStore) {
    this.#settings = settingsStore
  }

  readonly sizes = $derived.by(() =>
    scaleTextSizes(this.#designSizes(), this.#settings.value.terminal.fontSize),
  )

  /** Read once: tokens.css on `:root` never changes. */
  #designSizes(): TextSizes {
    this.#base ??= readBaseTextSizes((name) => readTokenPx(name))
    return this.#base
  }
}

export const textSize = new TextSizeStore(settings)
