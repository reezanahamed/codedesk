/**
 * The one icon set of the app (24×24 stroke icons, drawn from the approved mockups).
 * Components render icons with `<Icon name="…" />`, never with inline SVG copies.
 */

/** One SVG child element. Attribute names are SVG attribute names. */
export type IconShape =
  | { tag: 'path'; d: string }
  | { tag: 'rect'; x: number; y: number; width: number; height: number; rx?: number }
  | { tag: 'circle'; cx: number; cy: number; r: number }

export interface IconDef {
  shapes: IconShape[]
  /** Stroke width in viewBox units (24). */
  strokeWidth: number
}

const path = (d: string): IconShape => ({ tag: 'path', d })

/** Stroke widths used by the mockups for each family of icons. */
const STROKE = { thin: 1.6, normal: 1.8, bold: 2 } as const

export const ICONS = {
  files: {
    strokeWidth: STROKE.normal,
    shapes: [path('M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z')],
  },
  server: {
    strokeWidth: STROKE.normal,
    shapes: [
      { tag: 'rect', x: 3, y: 4, width: 18, height: 7, rx: 1.5 },
      { tag: 'rect', x: 3, y: 13, width: 18, height: 7, rx: 1.5 },
      path('M7 7.5h.01M7 16.5h.01'),
    ],
  },
  settings: {
    strokeWidth: STROKE.normal,
    shapes: [
      path('M4 7h9M17 7h3M4 17h3M11 17h9'),
      { tag: 'circle', cx: 15, cy: 7, r: 2 },
      { tag: 'circle', cx: 9, cy: 17, r: 2 },
    ],
  },
  terminal: { strokeWidth: STROKE.normal, shapes: [path('M5 16l5-4-5-4'), path('M12 17h7')] },
  plus: { strokeWidth: STROKE.bold, shapes: [path('M12 5v14M5 12h14')] },
  more: {
    strokeWidth: STROKE.bold,
    shapes: [path('M5 12h.01M12 12h.01M19 12h.01')],
  },
  close: { strokeWidth: STROKE.bold, shapes: [path('M6 6l12 12M18 6L6 18')] },
  'chevron-down': { strokeWidth: STROKE.bold, shapes: [path('M6 9l6 6 6-6')] },
  'chevron-up': { strokeWidth: STROKE.bold, shapes: [path('M6 15l6-6 6 6')] },
  'chevron-right': { strokeWidth: STROKE.bold, shapes: [path('M9 6l6 6-6 6')] },
  refresh: {
    strokeWidth: STROKE.normal,
    shapes: [path('M20 11a8 8 0 1 0-2.3 5.7'), path('M20 4v7h-7')],
  },
  collapse: { strokeWidth: STROKE.normal, shapes: [path('M7 15l5-5 5 5'), path('M4 4h16')] },
  minimize: { strokeWidth: STROKE.bold, shapes: [path('M5 12h14')] },
  maximize: {
    strokeWidth: STROKE.bold,
    shapes: [{ tag: 'rect', x: 5, y: 5, width: 14, height: 14 }],
  },
  'window-restore': {
    strokeWidth: STROKE.bold,
    shapes: [{ tag: 'rect', x: 5, y: 8, width: 11, height: 11 }, path('M8 8V5h11v11h-3')],
  },
  warning: {
    strokeWidth: STROKE.normal,
    shapes: [path('M12 3l10 18H2z'), path('M12 10v5M12 18h.01')],
  },
  error: {
    strokeWidth: STROKE.bold,
    shapes: [{ tag: 'circle', cx: 12, cy: 12, r: 9 }, path('M12 7v6M12 16.5h.01')],
  },
  info: {
    strokeWidth: STROKE.bold,
    shapes: [{ tag: 'circle', cx: 12, cy: 12, r: 9 }, path('M12 11v6M12 7.5h.01')],
  },
  download: { strokeWidth: STROKE.bold, shapes: [path('M12 4v11M7 10l5 5 5-5M5 20h14')] },
  /** "Restored" bar icon (arrow going back around a circle). */
  restore: { strokeWidth: STROKE.bold, shapes: [path('M3 12a9 9 0 1 0 3-6.7'), path('M3 4v5h5')] },
  'file-binary': {
    strokeWidth: STROKE.thin,
    shapes: [
      path('M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8z'),
      path('M14 3v5h5M9 13h1M9 17h1M14 13h1M14 17h1'),
    ],
  },
} satisfies Record<string, IconDef>

export type IconName = keyof typeof ICONS
