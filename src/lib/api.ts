import type { Lang } from './lang'
import type { EnergyReport, Live, Policy, PowerEvent, Snapshot } from './types'

export interface Handlers {
  live: (v: Live) => void
  'policy-changed': (v: Policy) => void
  'events-changed': () => void
}

export interface Backend {
  invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T>
  listen<K extends keyof Handlers>(event: K, fn: Handlers[K]): Promise<() => void>
}

const inTauri = '__TAURI_INTERNALS__' in window

const backend: Promise<Backend> =
  import.meta.env.DEV && !inTauri
    ? import('./mock').then((m) => m.mock)
    : Promise.all([import('@tauri-apps/api/core'), import('@tauri-apps/api/event')]).then(([core, event]) => ({
        invoke: core.invoke,
        listen: (name, fn) => event.listen(name, (e) => (fn as (v: unknown) => void)(e.payload)),
      }))

const call = async <T>(cmd: string, args?: Record<string, unknown>) => (await backend).invoke<T>(cmd, args)

export const api = {
  listen: async <K extends keyof Handlers>(event: K, fn: Handlers[K]) => (await backend).listen(event, fn),
  snapshot: () => call<Snapshot>('get_snapshot'),
  savePolicy: (policy: Policy) => call<Policy>('save_policy', { policy }),
  setLanguage: (language: Lang) => call<Policy>('set_language', { language }),
  cancelCountdown: () => call<boolean>('cancel_countdown'),
  startTest: () => call<void>('start_selftest'),
  setAlarm: (enabled: boolean) => call<void>('set_alarm', { enabled }),
  events: () => call<PowerEvent[]>('get_events'),
  clearEvents: () => call<void>('clear_events'),
  exportEvents: () => call<string>('export_events'),
  energy: () => call<EnergyReport>('get_energy'),
  resetVoltageRange: () => call<void>('reset_voltage_range'),
  setAutostart: (enabled: boolean) => call<boolean>('set_autostart', { enabled }),
  quit: () => call<void>('quit_app'),
  demo: (linked: boolean, ac: boolean, battery: number | null) => call<void>('demo_set', { linked, ac, battery }),
}
