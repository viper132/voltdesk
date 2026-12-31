import { describe, expect, it } from 'vitest'
import { check, parseNumber, toDraft, toPolicy } from './form'
import type { Policy } from './types'

const policy: Policy = {
  enabled: true,
  action: 'hibernate',
  min_battery_pct: 15,
  min_runtime_mins: 5,
  outage_timeout_secs: 600,
  shutdown_grace_secs: 60,
  kwh_rate_idr: 1444.7,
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
  it('bolak-balik tanpa mengubah nilai', () => {
    expect(toPolicy(toDraft(policy), policy)).toEqual(policy)
    expect(check(toDraft(policy))).toEqual({})
  })
  it('membaca angka gaya Indonesia dan Inggris', () => {
    expect(['1.444,7', '1444.7', '1444,7', '1.500', '10'].map(parseNumber)).toEqual([1444.7, 1444.7, 1444.7, 1500, 10])
    expect(['', 'abc', '-5', '1e9'].map(parseNumber).every(Number.isNaN)).toBe(true)
  })
  it('menolak nilai di luar batas, tapi 0 menit padam boleh', () => {
    const d = toDraft(policy)
    expect(Object.keys(check({ ...d, min_battery_pct: '2', shutdown_grace_secs: '' }))).toEqual(['min_battery_pct', 'shutdown_grace_secs'])
    expect(check({ ...d, outage_mins: '0' })).toEqual({})
    expect(toPolicy({ ...d, outage_mins: '0' }, policy).outage_timeout_secs).toBe(0)
    expect(check({ ...d, outage_mins: '0,2' }).outage_mins).toBeDefined()
  })
})
