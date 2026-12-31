// Data tiruan untuk `npm run dev` di browser biasa. Tidak ikut masuk ke aplikasi jadi.
import type { Backend, Handlers } from './api'
import type { DailyEnergy, Live, Policy, PowerEvent, Sample, Snapshot } from './types'

const handlers = new Map<string, Set<(v: never) => void>>()
const emit = (name: string, v?: unknown) => handlers.get(name)?.forEach((f) => (f as (v: unknown) => void)(v))

const world = { linked: true, ac: true, battery: 100, test: 0, outage: 0, countdown: 0, muted: false, alarm: true }
let policy: Policy = {
  language: 'en',
  enabled: true,
  action: 'hibernate',
  min_battery_pct: 15,
  min_runtime_mins: 5,
  outage_timeout_secs: 600,
  shutdown_grace_secs: 60,
  currency: 'IDR',
  kwh_rate: 1444.7,
  rates: {},
  close_to_tray: true,
  open_on_countdown: true,
  pre_shutdown_script: null,
  pre_shutdown_timeout_secs: 30,
  post_restore_script: null,
  post_restore_delay_secs: 10,
  battery_install_date: '2024-01-03',
  selftest_interval_days: 30,
  last_selftest_timestamp: Date.now() / 1000 - 4 * 86400,
  tray_hint_shown: true,
}
let autostart = false
let events: PowerEvent[] = []

const pad = (n: number) => String(n).padStart(2, '0')
const day = (d: Date) => `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`

function log(severity: PowerEvent['severity'], event_type: string, message: string, at = new Date()) {
  const time_str = `${day(at)} ${pad(at.getHours())}:${pad(at.getMinutes())}:${pad(at.getSeconds())}`
  events = [{ id: events.length + 1, timestamp: at.getTime() / 1000, time_str, severity, event_type, message }, ...events]
  emit('events-changed')
}
log('WARNING', 'BLACKOUT', 'The PC is running on the UPS battery.', new Date(Date.now() - 20 * 86400e3))
log('INFO', 'GRID_RESTORE', 'Power is back after 59 seconds.', new Date(Date.now() - 20 * 86400e3 + 59e3))
log('INFO', 'TEST_PASSED', 'The manual test finished in 15 seconds.', new Date(Date.now() - 4 * 86400e3))

const load = (t: number) => {
  const busy = Math.sin(t / 420e3) > 0.2 ? 17 : 0
  return Math.round(11 + busy + Math.sin(t / 7e3) * 1.6 + Math.sin(t / 2.3e3)) * 13.2
}
const volt = (t: number) => Math.round(214 + Math.sin(t / 190e3) * 5 + Math.sin(t / 11e3) * 1.4)

const history: Sample[] = Array.from({ length: 1700 }, (_, i) => {
  const t = Date.now() - (1700 - i) * 2000
  const out = i > 1180 && i < 1230
  return { t, w: load(t), v: out ? null : volt(t), ac: !out }
})

const days: DailyEnergy[] = Array.from({ length: 37 }, (_, i) => {
  const kwh = i === 5 ? 0 : 0.7 + Math.abs(Math.sin(i * 1.7)) * 2.6 + (i % 9 === 0 ? 1.4 : 0)
  return { date: day(new Date(Date.now() - i * 86400e3)), kwh, cost: kwh * 1444.7, peak_watts: 303.6 + (i % 5) * 44, runtime_secs: Math.round(kwh * 14000) }
}).filter((d) => d.kwh > 0)

function live(): Live {
  const now = Date.now()
  const testing = world.test > 0
  const ac = world.ac && !testing
  const w = load(now)
  return {
    at: now,
    mode: !world.linked ? 'lost' : testing ? 'testing' : world.ac ? 'online' : 'battery',
    reading: world.linked
      ? {
          ac_present: ac,
          line_v: ac ? volt(now) : 0,
          load_pct: Math.round(w / 13.2),
          load_w: Math.round(w * 10) / 10,
          battery_pct: Math.round(world.battery),
          battery_v: ac ? 27.7 : 25.2,
          runtime_min: Math.round(world.battery * 4.5) / 10,
          need_replace: false,
          overload: false,
          alarm_on: world.alarm,
          last_cause: 8,
        }
      : null,
    device: {
      model: 'Back-UPS BGM2200-MSX',
      serial: 'DEMO',
      firmware: '481600G4-481700G1',
      made_on: '2024-01-03',
      max_w: 1320,
      battery_nominal_v: 24,
      transfer_low: 176,
      transfer_high: 298,
      sensitivity: 'medium',
    },
    outage_secs: world.outage ? Math.round((now - world.outage) / 1000) : null,
    countdown: world.countdown
      ? {
          remaining: Math.max(0, Math.ceil(policy.shutdown_grace_secs - (now - world.countdown) / 1000)),
          total: policy.shutdown_grace_secs,
          trigger: 'battery',
          action: policy.action,
        }
      : null,
    muted: world.muted ? ['battery', 'runtime', 'outage'] : [],
    executing: false,
    test_secs: testing ? (now - world.test) / 1000 : null,
  }
}

function tick() {
  if (world.test && Date.now() - world.test > 9000) {
    world.test = 0
    log('INFO', 'TEST_PASSED', 'The manual test finished in 9 seconds.')
  }
  if (!world.ac && !world.countdown && !world.muted && world.battery <= policy.min_battery_pct) {
    world.countdown = Date.now()
    log('CRITICAL', 'COUNTDOWN', 'The battery is at 15% or less. The PC will hibernate in 60 seconds.')
  }
  emit('live', live())
}
setInterval(tick, 1000)

const commands: Record<string, (a: Record<string, unknown>) => unknown> = {
  get_snapshot: (): Snapshot => ({ live: live(), history, policy, autostart, demo: true, version: '1.0.0', data_dir: '(browser)' }),
  save_policy: (a) => {
    const next = a.policy as Policy
    return (policy = { ...next, rates: { ...policy.rates, [policy.currency]: policy.kwh_rate, [next.currency]: next.kwh_rate } })
  },
  set_language: (a) => (policy = { ...policy, language: a.language as Policy['language'] }),
  cancel_countdown: () => {
    world.countdown = 0
    world.muted = true
    log('INFO', 'ABORT', 'Hibernation was cancelled by the user.')
    tick()
    return true
  },
  start_selftest: () => {
    if (!world.ac) throw 'The test needs grid power.'
    world.test = Date.now()
    tick()
  },
  set_alarm: (a) => {
    world.alarm = a.enabled as boolean
    log('INFO', 'ALARM', `The UPS alarm sound was turned ${world.alarm ? 'on' : 'off'}.`)
    tick()
  },
  get_events: () => events,
  clear_events: () => {
    events = []
  },
  export_events: () => 'C:\\Users\\hugom\\Downloads\\VoltDesk history.csv',
  get_energy: () => ({ lifetime_kwh: 46.58, min_v: 190, max_v: 229, days: days.map((d) => ({ ...d, cost: d.kwh * policy.kwh_rate })) }),
  reset_voltage_range: () => undefined,
  set_autostart: (a) => (autostart = a.enabled as boolean),
  quit_app: () => undefined,
  demo_set: (a) => {
    if (world.ac && !a.ac) {
      world.outage = Date.now()
      log('WARNING', 'BLACKOUT', 'The PC is running on the UPS battery, good for about 45 minutes.')
    }
    if (!world.ac && a.ac) {
      log('INFO', 'GRID_RESTORE', `Power is back after ${Math.round((Date.now() - world.outage) / 1000)} seconds.`)
      Object.assign(world, { outage: 0, countdown: 0, muted: false })
    }
    world.linked = a.linked as boolean
    world.ac = a.ac as boolean
    if (typeof a.battery === 'number') world.battery = a.battery
    tick()
  },
}

export const mock: Backend = {
  invoke: async (cmd, args = {}) => {
    const fn = commands[cmd]
    if (!fn) throw `Unknown command: ${cmd}`
    return structuredClone(fn(args)) as never
  },
  listen: async <K extends keyof Handlers>(event: K, fn: Handlers[K]) => {
    const set = handlers.get(event) ?? new Set()
    handlers.set(event, set)
    set.add(fn as never)
    return () => void set.delete(fn as never)
  },
}
