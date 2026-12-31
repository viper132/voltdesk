import type { Lang } from './lang'

export type Mode = 'starting' | 'online' | 'battery' | 'testing' | 'lost'
export type Trigger = 'battery' | 'runtime' | 'outage'
export type Action = 'hibernate' | 'shutdown'

export interface Reading {
  ac_present: boolean
  line_v: number | null
  load_pct: number | null
  load_w: number | null
  battery_pct: number | null
  battery_v: number | null
  runtime_min: number | null
  need_replace: boolean
  overload: boolean
  alarm_on: boolean | null
  last_cause: number | null
}

export interface DeviceInfo {
  model: string
  serial: string
  firmware: string
  made_on: string | null
  max_w: number | null
  battery_nominal_v: number | null
  transfer_low: number | null
  transfer_high: number | null
  sensitivity: 'low' | 'medium' | 'high' | null
}

export interface Live {
  at: number
  mode: Mode
  reading: Reading | null
  device: DeviceInfo | null
  outage_secs: number | null
  countdown: { remaining: number; total: number; trigger: Trigger; action: Action } | null
  muted: Trigger[]
  executing: boolean
  test_secs: number | null
}

export interface Sample {
  t: number
  w: number | null
  v: number | null
  ac: boolean
}

export interface Policy {
  language: Lang
  enabled: boolean
  action: Action
  min_battery_pct: number
  min_runtime_mins: number
  outage_timeout_secs: number
  shutdown_grace_secs: number
  currency: string
  kwh_rate: number
  rates: Record<string, number>
  close_to_tray: boolean
  open_on_countdown: boolean
  pre_shutdown_script: string | null
  pre_shutdown_timeout_secs: number
  post_restore_script: string | null
  post_restore_delay_secs: number
  battery_install_date: string | null
  selftest_interval_days: number
  last_selftest_timestamp: number
  tray_hint_shown: boolean
}

export interface Snapshot {
  live: Live
  history: Sample[]
  policy: Policy
  autostart: boolean
  demo: boolean
  version: string
  data_dir: string
}

export interface PowerEvent {
  id: number
  timestamp: number
  time_str: string
  severity: 'INFO' | 'WARNING' | 'CRITICAL'
  event_type: string
  message: string
}

export interface DailyEnergy {
  date: string
  kwh: number
  /** Sudah dalam mata uang yang sedang dipilih. */
  cost: number
  peak_watts: number
  runtime_secs: number
}

export interface EnergyReport {
  lifetime_kwh: number
  min_v: number | null
  max_v: number | null
  days: DailyEnergy[]
}
