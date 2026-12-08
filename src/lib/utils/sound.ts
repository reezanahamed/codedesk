import { ALERT_SOUND } from '../constants'

let context: AudioContext | null = null

/**
 * Play the alert sound (two short tones that fade out). Does nothing where
 * Web Audio is missing (tests) or the sound can't start.
 */
export function playAlertSound(): void {
  try {
    if (typeof AudioContext === 'undefined') return
    context ??= new AudioContext()
    // A context made before any click starts suspended in some webviews.
    void context.resume().catch(() => {})
    const start = context.currentTime
    ALERT_SOUND.tones.forEach((frequency, index) => {
      if (!context) return
      const at = start + index * ALERT_SOUND.toneSeconds
      const oscillator = context.createOscillator()
      const gain = context.createGain()
      oscillator.frequency.value = frequency
      gain.gain.setValueAtTime(ALERT_SOUND.volume, at)
      gain.gain.exponentialRampToValueAtTime(ALERT_SOUND.fadeTo, at + ALERT_SOUND.toneSeconds)
      oscillator.connect(gain).connect(context.destination)
      oscillator.start(at)
      oscillator.stop(at + ALERT_SOUND.toneSeconds)
    })
  } catch (error) {
    console.warn("The alert sound couldn't play", error)
  }
}
