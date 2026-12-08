import { LanguageDescription } from '@codemirror/language'
import { languages } from '@codemirror/language-data'

/** File names the language list doesn't know, shown like a language it does. */
const SHOWN_AS: [pattern: RegExp, language: string][] = [
  // Svelte has no official mode; HTML colors its markup, script and style parts.
  [/\.(svelte|astro)$/i, 'HTML'],
  [/\.(jsonc|jsonl|json5|webmanifest)$|^\.(prettierrc|babelrc|eslintrc)$/i, 'JSON'],
  [/^(Cargo|poetry|uv)\.lock$/, 'TOML'],
  [/\.zsh$|^\.?(bashrc|bash_profile|profile|zshrc|envrc)$|^\.env(\..+)?$/, 'Shell'],
  [/^(Dockerfile|Containerfile)(\..+)?$|\.dockerfile$/i, 'Dockerfile'],
]

/** Language of a file by its name; its code is loaded only when used. */
export function languageOf(path: string): LanguageDescription | null {
  const name = path.slice(path.lastIndexOf('/') + 1)
  const alias = SHOWN_AS.find(([pattern]) => pattern.test(name))?.[1]
  if (alias) return LanguageDescription.matchLanguageName(languages, alias, false)
  return LanguageDescription.matchFilename(languages, name)
}
