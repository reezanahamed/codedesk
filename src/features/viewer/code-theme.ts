import { HighlightStyle, syntaxHighlighting } from '@codemirror/language'
import type { Extension } from '@codemirror/state'
import { EditorView } from '@codemirror/view'
import { tags as t } from '@lezer/highlight'
import { cssVar } from '../../lib/theme/theme'

/** CSS classes the code editor puts on its own marks. */
export const CODE_CLASSES = {
  targetLine: 'cm-target-line',
  match: 'cm-find-match',
  activeMatch: 'cm-find-active',
} as const

/** CodeMirror look, from design tokens only (ui-spec §4 "Viewer code", §5.7). */
const theme = EditorView.theme(
  {
    '&': {
      height: '100%',
      color: cssVar('text'),
      backgroundColor: cssVar('bg-viewer'),
      fontSize: cssVar('viewer-font-size'),
    },
    '&.cm-focused': { outline: 'none' },
    '.cm-scroller': {
      fontFamily: cssVar('font-mono'),
      lineHeight: cssVar('viewer-line-height'),
    },
    '.cm-content': { padding: `${cssVar('space-8')} 0`, caretColor: 'transparent' },
    '.cm-line': { padding: `0 ${cssVar('space-14')} 0 0` },
    '.cm-gutters': {
      border: 'none',
      color: cssVar('text-dim'),
      backgroundColor: cssVar('bg-viewer'),
    },
    '.cm-lineNumbers .cm-gutterElement': {
      minWidth: cssVar('line-number-width'),
      padding: `0 ${cssVar('space-12')} 0 ${cssVar('space-4')}`,
    },
    '.cm-cursorLayer': { display: 'none' },
    '.cm-selectionBackground, ::selection': {
      backgroundColor: cssVar('terminal-selection-inactive'),
    },
    '&.cm-focused > .cm-scroller > .cm-selectionLayer .cm-selectionBackground': {
      backgroundColor: cssVar('terminal-selection'),
    },
    [`.${CODE_CLASSES.targetLine}`]: { backgroundColor: cssVar('viewer-target-line') },
    [`.${CODE_CLASSES.match}`]: { backgroundColor: cssVar('terminal-find-match') },
    [`.${CODE_CLASSES.activeMatch}`]: { backgroundColor: cssVar('terminal-find-active') },
  },
  { dark: true },
)

const highlight = HighlightStyle.define([
  { tag: [t.keyword, t.modifier, t.operatorKeyword], color: cssVar('syntax-keyword') },
  { tag: [t.string, t.special(t.string), t.regexp, t.inserted], color: cssVar('syntax-string') },
  { tag: [t.number, t.bool, t.null, t.atom, t.escape], color: cssVar('syntax-number') },
  {
    tag: [t.function(t.variableName), t.function(t.propertyName), t.macroName, t.link, t.url],
    color: cssVar('syntax-function'),
  },
  { tag: [t.typeName, t.className, t.namespace], color: cssVar('syntax-type') },
  { tag: [t.tagName, t.deleted, t.invalid], color: cssVar('syntax-tag') },
  { tag: [t.attributeName, t.propertyName, t.labelName], color: cssVar('syntax-function') },
  { tag: [t.comment, t.meta], color: cssVar('syntax-comment') },
  { tag: [t.punctuation, t.operator], color: cssVar('syntax-punctuation') },
  { tag: t.heading, color: cssVar('syntax-keyword'), fontWeight: cssVar('font-weight-semibold') },
  { tag: t.strong, fontWeight: cssVar('font-weight-semibold') },
  { tag: t.emphasis, fontStyle: 'italic' },
])

export const codeTheme: Extension = [theme, syntaxHighlighting(highlight)]
