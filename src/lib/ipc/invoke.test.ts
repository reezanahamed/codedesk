import { describe, expect, it } from 'vitest'
import { isAppError, toAppError, UNKNOWN_ERROR_CODE } from './invoke'

describe('ipc/invoke error helpers', () => {
  it('recognises an AppError shape', () => {
    expect(isAppError({ code: 'x', message: 'y' })).toBe(true)
    expect(isAppError({ code: 1, message: 'y' })).toBe(false)
    expect(isAppError(null)).toBe(false)
    expect(isAppError('text')).toBe(false)
  })

  it('converts an Error instance', () => {
    expect(toAppError(new Error('bad'))).toEqual({ code: UNKNOWN_ERROR_CODE, message: 'bad' })
  })
})
