import { Compartment, EditorState, StateEffect, StateField } from '@codemirror/state'
import {
  Decoration,
  drawSelection,
  EditorView,
  highlightSpecialChars,
  keymap,
  lineNumbers,
  type DecorationSet,
} from '@codemirror/view'
import { VIEWER_FIND_MAX_MATCHES } from '../../lib/constants'
import type { FilePosition } from '../../lib/stores/viewer.svelte'
import type { FindDirection, FindResults } from '../../lib/ui/types'
import { clamp } from '../../lib/utils/math'
import { languageOf } from './code-language'
import { CODE_CLASSES, codeTheme } from './code-theme'
import { normalizeLineEnds, textChange } from './text-change'
import { findMatches, matchFrom, type TextMatch } from './text-search'

/** A decoration set replaced as a whole by an effect, and moved along by edits. */
function markField() {
  const set = StateEffect.define<DecorationSet>()
  const field = StateField.define<DecorationSet>({
    create: () => Decoration.none,
    update(marks, transaction) {
      let next = marks.map(transaction.changes)
      for (const effect of transaction.effects) if (effect.is(set)) next = effect.value
      return next
    },
    provide: (self) => EditorView.decorations.from(self),
  })
  return { set, field }
}

const targetLine = markField()
const findMarks = markField()
const targetLineMark = Decoration.line({ class: CODE_CLASSES.targetLine })
const matchMark = Decoration.mark({ class: CODE_CLASSES.match })
const activeMatchMark = Decoration.mark({ class: CODE_CLASSES.activeMatch })

export interface CodeEditorOptions {
  /** Decides the syntax colors. */
  path: string
  text: string
  /** First visible line (1-based). */
  topLine: number
  /** The user scrolled. */
  onTopLine: (line: number) => void
}

/**
 * Read-only code view on CodeMirror 6 (only visible lines are in the page).
 * Plain class, no Svelte: `CodeView.svelte` connects it to the store.
 */
export class CodeEditor {
  readonly #view: EditorView
  #text: string
  #term = ''
  #matches: TextMatch[] = []
  #active = -1
  #destroyed = false

  constructor(parent: HTMLElement, { path, text, topLine, onTopLine }: CodeEditorOptions) {
    this.#text = normalizeLineEnds(text)
    const language = new Compartment()
    const state = EditorState.create({
      doc: this.#text,
      extensions: [
        // Not editable, but focusable: keyboard scrolling, selecting and copying
        // work (https://codemirror.net/examples/readonly/).
        EditorState.readOnly.of(true),
        EditorView.editable.of(false),
        EditorView.contentAttributes.of({ tabindex: '0', 'aria-label': path }),
        lineNumbers(),
        drawSelection(),
        highlightSpecialChars(),
        // The browser would select only the lines that are in the page.
        keymap.of([{ key: 'Mod-a', run: (view) => this.#selectAll(view) }]),
        targetLine.field,
        findMarks.field,
        language.of([]),
        codeTheme,
      ],
    })
    const top = state.doc.line(clamp(topLine, 1, state.doc.lines)).from
    this.#view = new EditorView({
      state,
      parent,
      scrollTo: EditorView.scrollIntoView(top, { y: 'start', yMargin: 0 }),
    })
    this.#view.scrollDOM.addEventListener('scroll', () => onTopLine(this.#topLine()), {
      passive: true,
    })
    languageOf(path)
      ?.load()
      .then((support) => {
        if (!this.#destroyed) this.#view.dispatch({ effects: language.reconfigure(support) })
      })
      // Plain text is fine without colors.
      .catch((error: unknown) => console.warn('Syntax colors did not load', error))
  }

  /** Live reload: change only what differs. While finding, resolves to the new
   * counts (the find bar shows them); else `null`. */
  setText(text: string): FindResults | null {
    const next = normalizeLineEnds(text)
    const changes = textChange(this.#text, next)
    if (!changes) return null
    this.#text = next
    this.#view.dispatch({ changes })
    if (!this.#term) return null
    this.#search(this.#term)
    this.#active = Math.min(this.#active, this.#matches.length - 1)
    this.#drawMatches()
    return this.#results()
  }

  /** Scroll to a line, put the cursor there and highlight it. */
  goTo({ line, column }: FilePosition): void {
    const { doc } = this.#view.state
    const target = doc.line(clamp(line, 1, doc.lines))
    const position = Math.min(target.from + Math.max(0, (column ?? 1) - 1), target.to)
    this.#view.dispatch({
      selection: { anchor: position },
      effects: [
        targetLine.set.of(Decoration.set(targetLineMark.range(target.from))),
        EditorView.scrollIntoView(position, { y: 'center' }),
      ],
    })
  }

  /** Find bar: mark all matches and go to one of them. */
  find(term: string, direction: FindDirection): FindResults {
    const changed = term !== this.#term
    if (changed) this.#search(term)
    const count = this.#matches.length
    if (count === 0) {
      this.#active = -1
    } else if (changed || direction === 'typing') {
      this.#active = matchFrom(this.#matches, this.#view.state.selection.main.from)
    } else {
      this.#active = (this.#active + (direction === 'next' ? 1 : -1) + count) % count
    }
    this.#drawMatches()
    const match = this.#matches[this.#active]
    if (match) {
      this.#view.dispatch({
        selection: { anchor: match.from, head: match.to },
        effects: EditorView.scrollIntoView(match.from, { y: 'center' }),
      })
    }
    return this.#results()
  }

  #results(): FindResults {
    const count = this.#matches.length
    return count > VIEWER_FIND_MAX_MATCHES
      ? { index: -1, count: VIEWER_FIND_MAX_MATCHES }
      : { index: this.#active, count }
  }

  clearFind(): void {
    this.#term = ''
    this.#matches = []
    this.#active = -1
    this.#drawMatches()
  }

  focus(): void {
    this.#view.focus()
  }

  destroy(): void {
    this.#destroyed = true
    this.#view.destroy()
  }

  #search(term: string): void {
    this.#term = term
    this.#matches = findMatches(this.#text, term, VIEWER_FIND_MAX_MATCHES)
  }

  #drawMatches(): void {
    const marks = this.#matches.map(({ from, to }, index) =>
      (index === this.#active ? activeMatchMark : matchMark).range(from, to),
    )
    this.#view.dispatch({ effects: findMarks.set.of(Decoration.set(marks)) })
  }

  #selectAll(view: EditorView): boolean {
    view.dispatch({ selection: { anchor: 0, head: view.state.doc.length } })
    return true
  }

  #topLine(): number {
    const view = this.#view
    // From scrollTop only: measuring elements here would force a layout per scroll event.
    const height = view.scrollDOM.scrollTop - view.documentPadding.top
    return view.state.doc.lineAt(view.lineBlockAtHeight(height).from).number
  }
}
