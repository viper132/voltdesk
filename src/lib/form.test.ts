import { afterEach, describe, expect, it, vi } from 'vitest'
import { check, parseNumber, toDraft, toPolicy, withCurrency } from './form'
import { setLang, type Lang } from './lang'
import type { Policy } from './types'

vi.stubGlobal('document', { documentElement: {} })
afterEach(() => setLang('en'))

const policy: Policy = {
  language: 'en',
  enabled: true,
  action: 'hibernate',
  min_battery_pct: 15,
  min_runtime_mins: 5,
  outage_timeout_secs: 600,
  shutdown_grace_secs: 60,
  currency: 'IDR',
  kwh_rate: 1444.7,
  rates: { USD: 0.1725 },
  close_to_tray: true,
  open_on_countdown: true,
  pre_shutdown_script: null,
  pre_shutdown_timeout_secs: 30,
  post_restore_script: null,
  post_restore_delay_secs: 10,
  battery_install_date: '2024-01-03',
  selftest_interval_days: 30,
  last_selftest_timestamp: 7,
  tray_hint_shown: false,
}

describe('formulir proteksi', () => {
  it.each<Lang>(['en', 'id'])('bolak-balik tanpa mengubah nilai (%s)', (lang) => {
    setLang(lang)
    for (const p of [policy, { ...policy, currency: 'USD', kwh_rate: 0.1725 }]) {
      expect(toPolicy(toDraft(p), p)).toEqual(p)
      expect(check(toDraft(p))).toEqual({})
    }
  })
  it('membaca angka sesuai bahasa', () => {
    const read = (lang: Lang, values: string[]) => (setLang(lang), values.map(parseNumber))
    expect(read('id', ['1.444,7', '1444.7', '1444,7', '1.500', '0.172', '10'])).toEqual([1444.7, 1444.7, 1444.7, 1500, 0.172, 10])
    expect(read('en', ['1,444.7', '1444.7', '1444,7', '1,500', '0,172', '10'])).toEqual([1444.7, 1444.7, 1444.7, 1500, 0.172, 10])
    expect(read('en', ['', 'abc', '-5', '1e9', '1.2.3']).every(Number.isNaN)).toBe(true)
  })
  it('mengingat tarif per mata uang dan meminta yang belum ada', () => {
    const d = toDraft(policy)
    expect(withCurrency(d, 'USD', policy).kwh_rate).toBe('0.1725')
    expect(withCurrency(withCurrency(d, 'USD', policy), 'IDR', policy)).toEqual(d)
    expect(check(withCurrency(d, 'EUR', policy))).toEqual({ kwh_rate: 'Enter your electricity rate in EUR.' })
  })
  it('menolak nilai di luar batas, tapi 0 menit padam boleh', () => {
    const d = toDraft(policy)
    expect(Object.keys(check({ ...d, min_battery_pct: '2', shutdown_grace_secs: '' }))).toEqual(['min_battery_pct', 'shutdown_grace_secs'])
    expect(check({ ...d, outage_mins: '0' })).toEqual({})
    expect(toPolicy({ ...d, outage_mins: '0' }, policy).outage_timeout_secs).toBe(0)
    expect(check({ ...d, outage_mins: '0,2' }).outage_mins).toBeDefined()
  })
})
