/**
 * Flow control, UI side: counts output bytes the renderer has drawn and
 * acknowledges them to Rust in steps (one IPC call per `step` bytes, not per chunk).
 * Rust pauses reading while too much is unacknowledged (core-pty `FlowControl`).
 */
export class AckCounter {
  #pending = 0
  readonly #step: number
  readonly #send: (bytes: number) => void

  constructor(step: number, send: (bytes: number) => void) {
    this.#step = step
    this.#send = send
  }

  /** `bytes` were drawn. Sends an ack once a full step has built up. */
  drawn(bytes: number): void {
    this.#pending += bytes
    if (this.#pending >= this.#step) {
      const bytesToAck = this.#pending
      this.#pending = 0
      this.#send(bytesToAck)
    }
  }
}
