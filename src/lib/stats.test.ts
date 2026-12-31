import { afterEach, describe, expect, it, vi } from 'vitest'
import { age, clock, currencies, duration, money, monthsSince } from './format'
import { setLang } from './lang'
import { appendSample, byMonth, dailyAverage, daysInMonth, lastDays, lastOutage, niceScale, outageSpans } from './stats'
import type { DailyEnergy, Live, PowerEvent } from './types'

const d = (date: string, kwh: number): DailyEnergy => ({ date, kwh, cost: kwh * 1000, peak_watts: 1, runtime_secs: 1 })
vi.stubGlobal('document', { documentElement: {} })
afterEach(() => setLang('en'))

const e = (event_type: string, timestamp: number) => ({ event_type, timestamp }) as PowerEvent

describe('energi', () => {
  it('mengisi hari kosong dan melewati pergantian tahun', () => {
    const r = lastDays([d('2026-12-31', 2)], 3, new Date(2027, 0, 1, 10))
    expect(r.map((x) => [x.date, x.record?.kwh ?? null])).toEqual([
      ['2026-12-30', null],
      ['2026-12-31', 2],
      ['2027-01-01', null],
    ])
  })
  it('rata-rata harian tidak menghitung hari yang belum selesai', () => {
    expect(dailyAverage([d('2027-01-01', 0.1), d('2026-12-31', 2), d('2026-12-30', 4)], '2027-01-01')).toBe(3)
    expect(dailyAverage([d('2027-01-01', 1)], '2027-01-01')).toBe(1)
    expect(dailyAverage([], '2027-01-01')).toBe(0)
  })
  it('menjumlah per bulan, terbaru di atas', () => {
    const m = byMonth([d('2026-12-02', 1), d('2026-12-01', 2), d('2026-11-30', 4)])
    expect(m.map((x) => [x.key, x.kwh, x.days])).toEqual([
      ['2026-12', 3, 2],
      ['2026-11', 4, 1],
    ])
    expect(daysInMonth('2028-02')).toBe(29)
  })
})

describe('grafik', () => {
  const live = (at: number, ac = true) => ({ at, mode: ac ? 'online' : 'battery', reading: { ac_present: ac, line_v: ac ? 220 : 0, load_w: 100 } }) as Live
  it('menambah titik, dan hasilnya sama kalau dipanggil dua kali', () => {
    const h = appendSample([], live(10_000))
    expect(appendSample(h, live(12_000, false))).toEqual(appendSample(h, live(12_000, false)))
    expect(appendSample(h, live(12_000, false))[1]).toEqual({ t: 12_000, w: 100, v: null, ac: false })
  })
  it('melewati data yang terlalu rapat dan dibatasi satu jam', () => {
    let h = appendSample([], live(10_000))
    expect(appendSample(h, live(11_000))).toBe(h)
    for (let i = 1; i < 2000; i++) h = appendSample(h, live(10_000 + i * 2000))
    expect(h.length).toBe(1800)
  })
})

describe('kejadian', () => {
  it('menghitung lama padam terakhir', () => {
    expect(lastOutage([e('TEST_PASSED', 300), e('GRID_RESTORE', 159), e('BLACKOUT', 100)])).toEqual({ at: 100_000, secs: 59 })
    expect(lastOutage([e('BLACKOUT', 100)])).toBeNull()
  })
  it('menggabungkan rentang padam', () => {
    const s = [true, false, false, true, false].map((ac, t) => ({ t, w: 1, v: 1, ac }))
    expect(outageSpans(s)).toEqual([
      { from: 1, to: 3 },
      { from: 4, to: 4 },
    ])
  })
})

describe('format', () => {
  it('uang memakai desimal yang wajar', () => {
    const show = (v: number, currency: string, kwh_rate: number) => money(v, { currency, kwh_rate }).replace(/\s/g, ' ')
    expect(show(3034.4, 'IDR', 1444.7)).toBe('Rp 3,034')
    expect(show(12.5, 'USD', 0.17)).toBe('$12.50')
    expect(show(310.2, 'JPY', 31)).toBe('¥310')
    setLang('id')
    expect(show(3034.4, 'IDR', 1444.7)).toBe('Rp 3.034')
    expect(currencies().find((c) => c.code === 'USD')?.name).toBe('Dolar Amerika Serikat')
  })
  it('skala sumbu selalu memuat data', () => {
    for (const [a, b] of [[210, 219], [0, 528], [214, 214]] as const) {
      const s = niceScale(a, b)
      expect(s.lo).toBeLessThanOrEqual(a)
      expect(s.hi).toBeGreaterThanOrEqual(b)
      expect(s.marks.length).toBeGreaterThan(1)
      expect(s.marks.length).toBeLessThan(7)
    }
  })
  it('durasi dan umur', () => {
    expect([1, 59, 60, 605, 3900].map(duration)).toEqual(['1 second', '59 seconds', '1 minute', '10 minutes 5 seconds', '1 hour 5 minutes'])
    expect([1, 12, 35].map(age)).toEqual(['1 month', '1 year', '2 years 11 months'])
    setLang('id')
    expect([59, 60, 605, 3600, 3900].map(duration)).toEqual(['59 detik', '1 menit', '10 menit 5 detik', '1 jam', '1 jam 5 menit'])
    expect(monthsSince('2024-01-03', new Date(2026, 11, 31))).toBe(35)
    expect(monthsSince('2024-01-03', new Date(2027, 0, 3))).toBe(36)
    expect(clock(new Date(2026, 0, 1, 9, 5).getTime())).toBe('09.05')
    expect([0, 12, 35].map(age)).toEqual(['0 bulan', '1 tahun', '2 tahun 11 bulan'])
  })
})
