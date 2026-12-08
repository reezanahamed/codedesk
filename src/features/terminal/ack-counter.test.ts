import { describe, expect, it, vi } from 'vitest'
import { AckCounter } from './ack-counter'

describe('AckCounter (flow control)', () => {
  it('acks once a full step has been drawn, with the exact total', () => {
    const send = vi.fn()
    const counter = new AckCounter(100, send)
    counter.drawn(40)
    counter.drawn(50)
    expect(send).not.toHaveBeenCalled()
    counter.drawn(30)
    expect(send).toHaveBeenCalledExactlyOnceWith(120)
    counter.drawn(99)
    expect(send).toHaveBeenCalledTimes(1)
    counter.drawn(1)
    expect(send).toHaveBeenLastCalledWith(100)
  })
})
