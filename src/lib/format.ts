const nf = (digits: number) =>
  new Intl.NumberFormat('id-ID', { minimumFractionDigits: digits, maximumFractionDigits: digits })
const n0 = nf(0)
const n1 = nf(1)
const n2 = nf(2)

export const DASH = '\u2013'

export const int = (v: number | null | undefined) => (v == null ? DASH : n0.format(v))
export const dec1 = (v: number | null | undefined) => (v == null ? DASH : n1.format(v))
export const kwh = (v: number) => (v >= 100 ? n0.format(v) : n2.format(v))
export const rupiah = (v: number) => `Rp${n0.format(v)}`

export function duration(secs: number): string {
  const s = Math.max(0, Math.round(secs))
  if (s < 60) return `${s} detik`
  if (s < 3600) return s % 60 ? `${Math.floor(s / 60)} menit ${s % 60} detik` : `${s / 60} menit`
  const m = Math.floor((s % 3600) / 60)
  return m ? `${Math.floor(s / 3600)} jam ${m} menit` : `${Math.floor(s / 3600)} jam`
}

/** "YYYY-MM-DD" dibaca sebagai tanggal lokal, bukan UTC. */
export const parseDay = (s: string) => new Date(`${s}T00:00:00`)

const dayFmt = new Intl.DateTimeFormat('id-ID', { day: 'numeric', month: 'long', year: 'numeric' })
const shortFmt = new Intl.DateTimeFormat('id-ID', { day: 'numeric', month: 'short' })
const monthFmt = new Intl.DateTimeFormat('id-ID', { month: 'long', year: 'numeric' })
export const longDay = (d: Date) => dayFmt.format(d)
export const shortDay = (d: Date) => shortFmt.format(d)
export const monthName = (d: Date) => monthFmt.format(d)

export function clock(ms: number, seconds = false): string {
  const d = new Date(ms)
  const p = (n: number) => String(n).padStart(2, '0')
  return `${p(d.getHours())}.${p(d.getMinutes())}${seconds ? `.${p(d.getSeconds())}` : ''}`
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
  return [y && `${y} tahun`, (m || !y) && `${m} bulan`].filter(Boolean).join(' ')
}
