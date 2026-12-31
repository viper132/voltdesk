import { parseDay } from './format'
import type { DailyEnergy, Live, PowerEvent, Sample } from './types'

const KEEP = 1800

const pad = (n: number) => String(n).padStart(2, '0')
export const dayKey = (d: Date) => `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`

/** Deret hari berurutan yang berakhir hari ini. Hari tanpa catatan bernilai null. */
export function lastDays(days: DailyEnergy[], count: number, now = new Date()) {
  const byDate = new Map(days.map((d) => [d.date, d]))
  return Array.from({ length: count }, (_, i) => {
    const date = dayKey(new Date(now.getFullYear(), now.getMonth(), now.getDate() - (count - 1 - i)))
    return { date, record: byDate.get(date) ?? null }
  })
}

export function byMonth(days: DailyEnergy[]) {
  const months = new Map<string, { key: string; kwh: number; cost: number; days: number; peak: number }>()
  for (const d of days) {
    const key = d.date.slice(0, 7)
    const m = months.get(key) ?? { key, kwh: 0, cost: 0, days: 0, peak: 0 }
    m.kwh += d.kwh
    m.cost += d.cost_idr
    m.days += 1
    m.peak = Math.max(m.peak, d.peak_watts)
    months.set(key, m)
  }
  return [...months.values()].sort((a, b) => b.key.localeCompare(a.key))
}

/** Rata-rata 30 hari tercatat terakhir. Hari ini dilewati karena belum selesai. */
export function dailyAverage(days: DailyEnergy[], today: string) {
  const full = days.filter((d) => d.date !== today).slice(0, 30)
  const used = full.length ? full : days
  return used.length ? used.reduce((sum, d) => sum + d.kwh, 0) / used.length : 0
}

/** Padam terakhir yang sudah selesai, dari catatan terbaru ke terlama. */
export function lastOutage(events: PowerEvent[]) {
  const end = events.findIndex((e) => e.event_type === 'GRID_RESTORE')
  if (end < 0) return null
  const start = events.slice(end).find((e) => e.event_type === 'BLACKOUT')
  if (!start) return null
  return { at: start.timestamp * 1000, secs: events[end]!.timestamp - start.timestamp }
}

export const lastTest = (events: PowerEvent[]) => events.find((e) => e.event_type.startsWith('TEST_')) ?? null

/** Batas sumbu yang bulat dan jumlah garis bantu yang wajar. */
export function niceScale(min: number, max: number, ticks = 3) {
  const span = Math.max(max - min, 1)
  const raw = span / ticks
  const mag = 10 ** Math.floor(Math.log10(raw))
  const step = [1, 2, 5, 10].map((m) => m * mag).find((s) => s >= raw) ?? raw
  const lo = Math.floor(min / step) * step
  const hi = Math.max(Math.ceil(max / step) * step, lo + step)
  const marks: number[] = []
  for (let v = lo; v <= hi + step / 1e6; v += step) marks.push(Math.round(v * 1e6) / 1e6)
  return { lo, hi, marks }
}

/** Harus murni: React boleh memanggilnya lebih dari sekali untuk pembaruan yang sama. */
export function appendSample(history: Sample[], live: Live): Sample[] {
  if (live.at - (history.at(-1)?.t ?? 0) < 1900) return history
  const r = live.mode === 'lost' ? null : live.reading
  const sample = { t: live.at, w: r?.load_w ?? null, v: r?.ac_present ? r.line_v : null, ac: r?.ac_present ?? true }
  return [...history.slice(-(KEEP - 1)), sample]
}

/** Rentang waktu saat PC memakai baterai, untuk diarsir di grafik. */
export function outageSpans(samples: Sample[]) {
  const spans: { from: number; to: number }[] = []
  let open: { from: number; to: number } | null = null
  for (const s of samples) {
    if (!s.ac) {
      if (open) open.to = s.t
      else spans.push((open = { from: s.t, to: s.t }))
    } else if (open) {
      open.to = s.t
      open = null
    }
  }
  return spans
}

export const daysInMonth = (key: string) => {
  const d = parseDay(`${key}-01`)
  return new Date(d.getFullYear(), d.getMonth() + 1, 0).getDate()
}
