import {
  isAllowedAppShortcut,
  matchesShortcut,
  parseShortcut,
  sameShortcut,
  type ShortcutSpec,
} from './keybindings'

/** An action the user can run — from a shortcut, a button or (v2) the palette. */
export interface Command {
  /** Stable id, `area.action` (see COMMAND_IDS). */
  id: string
  /** Short name shown in tooltips and menus. */
  title: string
  /** Shortcut text, e.g. "Ctrl+Shift+B". Optional. */
  shortcut?: string
  run: () => void
}

interface Entry {
  command: Command
  spec?: ShortcutSpec
}

/** All commands, registered once. Shortcuts, buttons and menus look them up here. */
export class CommandRegistry {
  #entries = new Map<string, Entry>()

  /** Add a command. Returns a function that removes it again. */
  register(command: Command): () => void {
    if (this.#entries.has(command.id)) throw new Error(`Command already registered: ${command.id}`)
    const spec = command.shortcut ? parseShortcut(command.shortcut) : undefined
    if (spec) {
      if (!isAllowedAppShortcut(spec)) {
        throw new Error(`${command.shortcut} is reserved for terminal programs (${command.id})`)
      }
      for (const other of this.#entries.values()) {
        if (other.spec && sameShortcut(other.spec, spec)) {
          throw new Error(`${command.shortcut} is used by ${other.command.id} and ${command.id}`)
        }
      }
    }
    this.#entries.set(command.id, { command, spec })
    return () => this.#entries.delete(command.id)
  }

  get(id: string): Command | undefined {
    return this.#entries.get(id)?.command
  }

  list(): Command[] {
    return [...this.#entries.values()].map((entry) => entry.command)
  }

  /** Run a command by id. Returns false if there is no such command. */
  run(id: string): boolean {
    const command = this.get(id)
    command?.run()
    return command !== undefined
  }

  /** Shortcut text for tooltips, e.g. "Ctrl+Shift+B". */
  shortcutOf(id: string): string | undefined {
    return this.get(id)?.shortcut
  }

  /**
   * Run the command bound to this key press, if any. Returns true when handled
   * (the caller then stops the event so the terminal doesn't also get it).
   */
  handleKeydown(event: KeyboardEvent): boolean {
    for (const { command, spec } of this.#entries.values()) {
      if (spec && matchesShortcut(spec, event)) {
        // A held-down shortcut runs once, but its repeats are still swallowed so
        // they don't reach the terminal as keystrokes.
        if (!event.repeat) command.run()
        return true
      }
    }
    return false
  }
}

/** The app's one registry. */
export const commands = new CommandRegistry()
