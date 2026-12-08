import {
  LAYOUT_SAVE_DEBOUNCE_MS,
  LAYOUT_STATE_KEY,
  SIDEBAR_WIDTH,
  VIEWER_WIDTH,
} from '../constants'
import { configGet, configSet } from '../ipc/config'
import type { AppError } from '../ipc/types'
import { debounce } from '../utils/debounce'
import { clamp } from '../utils/math'

/** Views of the sidebar picked in the activity bar. Settings is a tab, not a view. */
export const ACTIVITIES = ['files', 'ssh'] as const
export type Activity = (typeof ACTIVITIES)[number]

/** What is saved between starts (ui-spec §3: "sizes and open/closed state"). */
export interface LayoutState {
  sidebarWidth: number
  sidebarVisible: boolean
  viewerWidth: number
  viewerVisible: boolean
  activity: Activity
}

export const DEFAULT_LAYOUT: LayoutState = {
  sidebarWidth: SIDEBAR_WIDTH.default,
  sidebarVisible: true,
  viewerWidth: VIEWER_WIDTH.default,
  viewerVisible: true,
  activity: 'files',
}

/**
 * Read a saved layout. The file may be old, hand-edited or broken, so every
 * field is checked; bad fields fall back to the default.
 */
export function parseLayout(value: unknown): LayoutState {
  const record =
    typeof value === 'object' && value !== null ? (value as Record<string, unknown>) : {}
  const num = (v: unknown, fallback: number) =>
    typeof v === 'number' && Number.isFinite(v) ? v : fallback
  const bool = (v: unknown, fallback: boolean) => (typeof v === 'boolean' ? v : fallback)
  const activity = ACTIVITIES.find((a) => a === record.activity) ?? DEFAULT_LAYOUT.activity
  return {
    sidebarWidth: clamp(
      num(record.sidebarWidth, DEFAULT_LAYOUT.sidebarWidth),
      SIDEBAR_WIDTH.min,
      SIDEBAR_WIDTH.max,
    ),
    sidebarVisible: bool(record.sidebarVisible, DEFAULT_LAYOUT.sidebarVisible),
    viewerWidth: Math.max(num(record.viewerWidth, DEFAULT_LAYOUT.viewerWidth), VIEWER_WIDTH.min),
    viewerVisible: bool(record.viewerVisible, DEFAULT_LAYOUT.viewerVisible),
    activity,
  }
}

/** Largest viewer width for a window of this width. Never below the minimum. */
export function viewerMaxWidth(windowWidth: number): number {
  return Math.max(VIEWER_WIDTH.min, Math.floor(windowWidth * VIEWER_WIDTH.maxWindowRatio))
}

/** Panel sizes and visibility. Every change is saved (debounced) to the Rust state store. */
export class LayoutStore {
  sidebarWidth = $state(DEFAULT_LAYOUT.sidebarWidth)
  sidebarVisible = $state(DEFAULT_LAYOUT.sidebarVisible)
  viewerWidth = $state(DEFAULT_LAYOUT.viewerWidth)
  viewerVisible = $state(DEFAULT_LAYOUT.viewerVisible)
  activity = $state<Activity>(DEFAULT_LAYOUT.activity)
  /** Current window width; the viewer may use at most a share of it. */
  windowWidth = $state(typeof window === 'undefined' ? 0 : window.innerWidth)

  readonly viewerMax = $derived(viewerMaxWidth(this.windowWidth))
  /** Width actually drawn: the saved width, limited by the current window. */
  readonly viewerWidthShown = $derived(clamp(this.viewerWidth, VIEWER_WIDTH.min, this.viewerMax))

  /** Called when saving fails (set by the app to show an error toast). */
  onSaveError: (error: AppError) => void = () => {}
  /** Report only the first failure in a row, not one popup per drag. */
  #saveFailing = false

  #save = debounce(() => {
    configSet(LAYOUT_STATE_KEY, this.snapshot()).then(
      () => (this.#saveFailing = false),
      (error: AppError) => {
        if (!this.#saveFailing) this.onSaveError(error)
        this.#saveFailing = true
      },
    )
  }, LAYOUT_SAVE_DEBOUNCE_MS)

  snapshot(): LayoutState {
    return {
      sidebarWidth: this.sidebarWidth,
      sidebarVisible: this.sidebarVisible,
      viewerWidth: this.viewerWidth,
      viewerVisible: this.viewerVisible,
      activity: this.activity,
    }
  }

  /** Load the saved layout. Rejects with an AppError if the store can't be read. */
  async load(): Promise<void> {
    const saved = parseLayout(await configGet(LAYOUT_STATE_KEY))
    this.sidebarWidth = saved.sidebarWidth
    this.sidebarVisible = saved.sidebarVisible
    this.viewerWidth = saved.viewerWidth
    this.viewerVisible = saved.viewerVisible
    this.activity = saved.activity
  }

  /** Save now instead of waiting (e.g. before the window closes). */
  flush(): void {
    this.#save.flush()
  }

  setSidebarWidth(px: number): void {
    this.sidebarWidth = clamp(Math.round(px), SIDEBAR_WIDTH.min, SIDEBAR_WIDTH.max)
    this.#save()
  }

  setViewerWidth(px: number): void {
    this.viewerWidth = clamp(Math.round(px), VIEWER_WIDTH.min, this.viewerMax)
    this.#save()
  }

  toggleSidebar(): void {
    this.sidebarVisible = !this.sidebarVisible
    this.#save()
  }

  toggleViewer(): void {
    this.viewerVisible = !this.viewerVisible
    this.#save()
  }

  showViewer(): void {
    if (this.viewerVisible) return
    this.viewerVisible = true
    this.#save()
  }

  /** Pick a sidebar view. Always makes the sidebar visible. */
  setActivity(activity: Activity): void {
    this.activity = activity
    this.sidebarVisible = true
    this.#save()
  }
}

export const layout = new LayoutStore()
