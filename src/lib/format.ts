import { getLang, locale, tr } from './lang'
import type { Policy } from './types'

const cache = new Map<string, Intl.NumberFormat>()
function number(digits: number, currency?: string) {
  const key = `${locale()} ${digits} ${currency}`
  let f = cache.get(key)
  if (!f) {
    const money: Intl.NumberFormatOptions = currency ? { style: 'currency', currency, currencyDisplay: 'narrowSymbol' } : {}
    f = new Intl.NumberFormat(locale(), { ...money, minimumFractionDigits: digits, maximumFractionDigits: digits })
    cache.set(key, f)
  }
  return f
}

export const DASH = '\u2013'

export const int = (v: number | null | undefined) => (v == null ? DASH : number(0).format(v))
export const dec1 = (v: number | null | undefined) => (v == null ? DASH : number(1).format(v))
export const kwh = (v: number) => number(v >= 100 ? 0 : 2).format(v)
export const plain = (v: number) => v.toLocaleString(locale())

/** Mata uang dengan tarif ratusan per kWh, seperti rupiah, ditulis tanpa angka di belakang koma. */
export function money(v: number, p: Pick<Policy, 'currency' | 'kwh_rate'>) {
  const usual = new Intl.NumberFormat('en', { style: 'currency', currency: p.currency }).resolvedOptions().maximumFractionDigits ?? 2
  return number(p.kwh_rate >= 100 ? 0 : usual, p.currency).format(v)
}

export const currencySymbol = (code: string) =>
  number(0, code)
    .formatToParts(0)
    .find((x) => x.type === 'currency')?.value ?? code

export function currencies(): { code: string; name: string }[] {
  const names = new Intl.DisplayNames(locale(), { type: 'currency' })
  return Intl.supportedValuesOf('currency').map((code) => ({ code, name: names.of(code) ?? code }))
}

const unit = (n: number, en: string, id: string) => (getLang() === 'en' ? `${n} ${en}${n === 1 ? '' : 's'}` : `${n} ${id}`)
export const seconds = (n: number) => unit(n, 'second', 'detik')
export const minutes = (n: number) => unit(n, 'minute', 'menit')
export const days = (n: number) => unit(n, 'day', 'hari')
const hours = (n: number) => unit(n, 'hour', 'jam')

export function duration(secs: number): string {
  const s = Math.max(0, Math.round(secs))
  if (s < 60) return seconds(s)
  if (s < 3600) return s % 60 ? `${minutes(Math.floor(s / 60))} ${seconds(s % 60)}` : minutes(s / 60)
  const m = Math.floor((s % 3600) / 60)
  return m ? `${hours(Math.floor(s / 3600))} ${minutes(m)}` : hours(Math.floor(s / 3600))
}

/** "YYYY-MM-DD" dibaca sebagai tanggal lokal, bukan UTC. */
export const parseDay = (s: string) => new Date(`${s}T00:00:00`)

const date = (d: Date, options: Intl.DateTimeFormatOptions) => d.toLocaleDateString(locale(), options)
export const longDay = (d: Date) => date(d, { day: 'numeric', month: 'long', year: 'numeric' })
export const shortDay = (d: Date) => date(d, { day: 'numeric', month: 'short' })
export const monthName = (d: Date) => date(d, { month: 'long', year: 'numeric' })

export function clock(ms: number, withSeconds = false): string {
  const d = new Date(ms)
  const parts = [d.getHours(), d.getMinutes(), ...(withSeconds ? [d.getSeconds()] : [])]
  return parts.map((n) => String(n).padStart(2, '0')).join(tr(':', '.'))
}

export function monthsSince(day: string, now = new Date()): number | null {
  const d = parseDay(day)
  if (Number.isNaN(d.getTime())) return null
  const months = (now.getFullYear() - d.getFullYear()) * 12 + now.getMonth() - d.getMonth()
  return Math.max(0, months - (now.getDate() < d.getDate() ? 1 : 0))
}

export function age(months: number): string {
  const y = Math.floor(months / 12)
  const m = months % 12
  return [y && unit(y, 'year', 'tahun'), (m || !y) && unit(m, 'month', 'bulan')].filter(Boolean).join(' ')
}
