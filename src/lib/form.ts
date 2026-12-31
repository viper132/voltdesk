import { getLang, tr } from './lang'
import type { Policy } from './types'

type NumericKey =
  | 'min_battery_pct'
  | 'min_runtime_mins'
  | 'shutdown_grace_secs'
  | 'kwh_rate'
  | 'pre_shutdown_timeout_secs'
  | 'post_restore_delay_secs'
  | 'selftest_interval_days'
type TextKey = 'pre_shutdown_script' | 'post_restore_script' | 'battery_install_date'

/** Isian formulir disimpan sebagai teks supaya pengetikan tidak diubah di tengah jalan. */
export type Draft = Omit<Policy, NumericKey | TextKey | 'outage_timeout_secs'> & Record<NumericKey | TextKey | 'outage_mins', string>
export type NumberField = NumericKey | 'outage_mins'

export function numberText(n: number): string {
  const s = String(Math.round(n * 1e4) / 1e4)
  return getLang() === 'en' ? s : s.replace('.', ',')
}

export function toDraft(p: Policy): Draft {
  const { outage_timeout_secs, ...rest } = p
  return {
    ...rest,
    outage_mins: numberText(outage_timeout_secs / 60),
    min_battery_pct: numberText(p.min_battery_pct),
    min_runtime_mins: numberText(p.min_runtime_mins),
    shutdown_grace_secs: numberText(p.shutdown_grace_secs),
    kwh_rate: numberText(p.kwh_rate),
    pre_shutdown_timeout_secs: numberText(p.pre_shutdown_timeout_secs),
    post_restore_delay_secs: numberText(p.post_restore_delay_secs),
    selftest_interval_days: numberText(p.selftest_interval_days),
    pre_shutdown_script: p.pre_shutdown_script ?? '',
    post_restore_script: p.post_restore_script ?? '',
    battery_install_date: p.battery_install_date ?? '',
  }
}

/** Tarif terakhir untuk mata uang ini, atau kosong supaya pengguna mengisinya. */
export function withCurrency(d: Draft, currency: string, p: Policy): Draft {
  const known = currency === p.currency ? p.kwh_rate : p.rates[currency]
  return { ...d, currency, kwh_rate: known == null ? '' : numberText(known) }
}

/**
 * Pemisah ribuan mengikuti bahasa: "1,500" berarti 1500 dalam bahasa Inggris dan 1,5
 * dalam bahasa Indonesia. Di luar pola ribuan, titik dan koma sama-sama desimal.
 */
export function parseNumber(input: string): number {
  const s = input.trim()
  const [group, decimal] = getLang() === 'en' ? [',', '.'] : ['.', ',']
  if (new RegExp(`^[1-9]\\d{0,2}(\\${group}\\d{3})+(\\${decimal}\\d+)?$`).test(s)) return Number(s.replaceAll(group, '').replace(decimal, '.'))
  return /^\d+([.,]\d+)?$/.test(s) ? Number(s.replace(',', '.')) : NaN
}

type Errors = Partial<Record<keyof Draft, string>>

export function check(d: Draft): Errors {
  const errors: Errors = {}
  const range = (key: NumberField, min: number, max: number, whole: boolean, message: string) => {
    const n = parseNumber(d[key])
    if (!(n >= min && n <= max) || (whole && !Number.isInteger(n))) errors[key] = message
  }
  range('min_battery_pct', 5, 90, true, tr('The battery limit must be 5 to 90%.', 'Batas baterai harus 5 sampai 90%.'))
  range('min_runtime_mins', 1, 60, true, tr('The remaining time limit must be 1 to 60 minutes.', 'Batas sisa waktu harus 1 sampai 60 menit.'))
  range('outage_mins', 0, 180, false, tr('The outage limit must be 0 to 180 minutes.', 'Batas lama padam harus 0 sampai 180 menit.'))
  range('shutdown_grace_secs', 5, 300, true, tr('The countdown must be 5 to 300 seconds.', 'Hitung mundur harus 5 sampai 300 detik.'))
  range('pre_shutdown_timeout_secs', 5, 120, true, tr('The script time limit must be 5 to 120 seconds.', 'Batas waktu skrip harus 5 sampai 120 detik.'))
  range('post_restore_delay_secs', 5, 60, true, tr('The recovery script delay must be 5 to 60 seconds.', 'Jeda skrip pemulihan harus 5 sampai 60 detik.'))
  range('selftest_interval_days', 0, 365, true, tr('The test interval must be 0 to 365 days.', 'Jarak tes otomatis harus 0 sampai 365 hari.'))
  range(
    'kwh_rate',
    0,
    100_000,
    false,
    d.kwh_rate.trim()
      ? tr('The electricity rate must be 0 to 100,000.', 'Tarif listrik harus 0 sampai 100.000.')
      : tr(`Enter your electricity rate in ${d.currency}.`, `Isi tarif listrik dalam ${d.currency}.`),
  )
  const mins = parseNumber(d.outage_mins)
  if (mins > 0 && mins < 0.5)
    errors.outage_mins = tr('The outage limit must be at least half a minute, or 0 to turn it off.', 'Batas lama padam minimal setengah menit, atau 0 untuk mematikan.')
  return errors
}

export function toPolicy(d: Draft, base: Policy): Policy {
  const { outage_mins, ...rest } = d
  const n = parseNumber
  return {
    ...rest,
    outage_timeout_secs: Math.round(n(outage_mins) * 60),
    min_battery_pct: n(d.min_battery_pct),
    min_runtime_mins: n(d.min_runtime_mins),
    shutdown_grace_secs: n(d.shutdown_grace_secs),
    kwh_rate: n(d.kwh_rate),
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
