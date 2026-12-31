import type { Policy } from './types'

/** Isian formulir disimpan sebagai teks supaya pengetikan tidak diubah di tengah jalan. */
export interface Draft extends Omit<Policy, NumericKey | 'pre_shutdown_script' | 'post_restore_script' | 'battery_install_date'> {
  min_battery_pct: string
  min_runtime_mins: string
  outage_mins: string
  shutdown_grace_secs: string
  kwh_rate_idr: string
  pre_shutdown_timeout_secs: string
  post_restore_delay_secs: string
  selftest_interval_days: string
  pre_shutdown_script: string
  post_restore_script: string
  battery_install_date: string
}

type NumericKey =
  | 'min_battery_pct'
  | 'min_runtime_mins'
  | 'outage_timeout_secs'
  | 'shutdown_grace_secs'
  | 'kwh_rate_idr'
  | 'pre_shutdown_timeout_secs'
  | 'post_restore_delay_secs'
  | 'selftest_interval_days'

const text = (n: number) => String(Math.round(n * 100) / 100).replace('.', ',')

export function toDraft(p: Policy): Draft {
  const { outage_timeout_secs, ...rest } = p
  return {
    ...rest,
    outage_mins: text(outage_timeout_secs / 60),
    min_battery_pct: text(p.min_battery_pct),
    min_runtime_mins: text(p.min_runtime_mins),
    shutdown_grace_secs: text(p.shutdown_grace_secs),
    kwh_rate_idr: text(p.kwh_rate_idr),
    pre_shutdown_timeout_secs: text(p.pre_shutdown_timeout_secs),
    post_restore_delay_secs: text(p.post_restore_delay_secs),
    selftest_interval_days: text(p.selftest_interval_days),
    pre_shutdown_script: p.pre_shutdown_script ?? '',
    post_restore_script: p.post_restore_script ?? '',
    battery_install_date: p.battery_install_date ?? '',
  }
}

/** "1.444,7" dan "1444.7" sama-sama dibaca 1444,7. */
export function parseNumber(s: string): number {
  const t = s.trim()
  if (!/^\d[\d.,]*$/.test(t)) return NaN
  if (t.includes(',')) return Number(t.replaceAll('.', '').replace(',', '.'))
  return /^\d{1,3}(\.\d{3})+$/.test(t) ? Number(t.replaceAll('.', '')) : Number(t)
}

type Rule = [key: keyof Draft, min: number, max: number, whole: boolean, message: string]
const rules: Rule[] = [
  ['min_battery_pct', 5, 90, true, 'Batas baterai harus 5 sampai 90%.'],
  ['min_runtime_mins', 1, 60, true, 'Batas sisa waktu harus 1 sampai 60 menit.'],
  ['outage_mins', 0, 180, false, 'Batas lama padam harus 0 sampai 180 menit.'],
  ['shutdown_grace_secs', 5, 300, true, 'Hitung mundur harus 5 sampai 300 detik.'],
  ['kwh_rate_idr', 0, 100_000, false, 'Tarif listrik harus 0 sampai 100.000 rupiah.'],
  ['pre_shutdown_timeout_secs', 5, 120, true, 'Batas waktu skrip harus 5 sampai 120 detik.'],
  ['post_restore_delay_secs', 5, 60, true, 'Jeda skrip pemulihan harus 5 sampai 60 detik.'],
  ['selftest_interval_days', 0, 365, true, 'Jarak tes otomatis harus 0 sampai 365 hari.'],
]

export function check(d: Draft): Partial<Record<keyof Draft, string>> {
  const errors: Partial<Record<keyof Draft, string>> = {}
  for (const [key, min, max, whole, message] of rules) {
    const n = parseNumber(String(d[key]))
    if (!(n >= min && n <= max) || (whole && !Number.isInteger(n))) errors[key] = message
  }
  const mins = parseNumber(d.outage_mins)
  if (mins > 0 && mins < 0.5) errors.outage_mins = 'Batas lama padam minimal setengah menit, atau 0 untuk mematikan.'
  return errors
}

export function toPolicy(d: Draft, base: Policy): Policy {
  const { outage_mins, ...rest } = d
  const n = parseNumber
  return {
    ...base,
    ...rest,
    outage_timeout_secs: Math.round(n(outage_mins) * 60),
    min_battery_pct: n(d.min_battery_pct),
    min_runtime_mins: n(d.min_runtime_mins),
    shutdown_grace_secs: n(d.shutdown_grace_secs),
    kwh_rate_idr: n(d.kwh_rate_idr),
    pre_shutdown_timeout_secs: n(d.pre_shutdown_timeout_secs),
    post_restore_delay_secs: n(d.post_restore_delay_secs),
    selftest_interval_days: n(d.selftest_interval_days),
    pre_shutdown_script: d.pre_shutdown_script.trim() || null,
    post_restore_script: d.post_restore_script.trim() || null,
    battery_install_date: d.battery_install_date || null,
    last_selftest_timestamp: base.last_selftest_timestamp,
    tray_hint_shown: base.tray_hint_shown,
  }
}
