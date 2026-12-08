import '@testing-library/jest-dom/vitest'
// Design tokens, loaded like main.ts does, so code that reads a size token
// (e.g. the file row height for the virtual list) sees the real value.
import './src/lib/theme/tokens.css'

// jsdom has no ResizeObserver; components that observe their size get a no-op.
if (!('ResizeObserver' in globalThis)) {
  globalThis.ResizeObserver = class {
    observe(): void {}
    unobserve(): void {}
    disconnect(): void {}
  }
}

// jsdom has no layout: CodeMirror measures text with this and must get "nothing".
Range.prototype.getClientRects ??= () => [] as unknown as DOMRectList
