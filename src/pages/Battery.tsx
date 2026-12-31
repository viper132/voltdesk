import { useState } from 'react'
import { api } from '../lib/api'
import { age, dec1, int, longDay, minutes, monthsSince, parseDay, seconds } from '../lib/format'
import { tr } from '../lib/lang'
import { lastTest } from '../lib/stats'
import { causeText, eventTitle, unreadable } from '../lib/status'
import type { AppData } from '../lib/store'
import { Button, Confirm, Notice, Panel, Rows } from '../ui'

export function Battery({ data }: { data: AppData }) {
  const { live, policy, events } = data
  const [asking, setAsking] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const r = live.reading
  const d = live.device
  const pct = r?.battery_pct ?? 0
  const low = pct <= policy.min_battery_pct
  const installed = policy.battery_install_date ?? d?.made_on ?? null
  const months = installed ? monthsSince(installed) : null
  const test = lastTest(events)
  const testing = live.test_secs != null
  const nextTest = policy.selftest_interval_days
    ? longDay(new Date((policy.last_selftest_timestamp + policy.selftest_interval_days * 86_400) * 1000))
    : tr('off', 'mati')
  const unknown = tr('unknown', 'tidak diketahui')
  const never = tr('never', 'belum pernah')
  const sensitivity = { low: tr('low', 'rendah'), medium: tr('medium', 'sedang'), high: tr('high', 'tinggi') }
  const day = (s: string | null | undefined) => (s ? longDay(parseDay(s)) : unknown)
  const volts = (v: number | null | undefined) => (v == null ? unreadable() : `${int(v)} V`)

  return (
    <div className="space-y-5">
      <h1 className="text-2xl font-semibold tracking-[-0.02em]">{tr('Battery', 'Baterai')}</h1>

      {r?.need_replace && <Notice tone="bad">{tr('The UPS reports that its battery is weak and needs replacing.', 'UPS melaporkan baterainya lemah dan perlu diganti.')}</Notice>}
      {!r?.need_replace && months != null && months >= 34 && (
        <Notice tone="warn">
          {tr(
            `The battery is ${age(months)} old. UPS batteries usually need replacing after 3 to 5 years, so keep an eye on the test results.`,
            `Umur baterai sudah ${age(months)}. Baterai UPS umumnya perlu diganti setelah 3 sampai 5 tahun, jadi perhatikan hasil tesnya.`,
          )}
        </Notice>
      )}

      <Panel>
        <div className="flex items-end justify-between gap-6">
          <p className="text-[40px] leading-none font-semibold tracking-[-0.03em]">
            {int(r?.battery_pct)}
            <span className="ml-1 text-xl text-soft">%</span>
          </p>
          <p className="text-right text-[15px]">
            {r?.runtime_min == null
              ? tr('Remaining time not available', 'Sisa waktu tidak terbaca')
              : tr(
                  `Lasts ${minutes(Math.round(r.runtime_min))} at the current load`,
                  `Cukup untuk ${minutes(Math.round(r.runtime_min))} dengan beban sekarang`,
                )}
          </p>
        </div>
        <div className="relative mt-5 h-4 rounded bg-sunken">
          <div className={`h-full rounded transition-[width] duration-500 ${low ? 'bg-bad' : 'bg-ok'}`} style={{ width: `${pct}%` }} />
          <span className="absolute -inset-y-1.5 w-0.5 bg-ink" style={{ left: `${policy.min_battery_pct}%` }} />
        </div>
        <p className="mt-3 text-[13px] text-soft" style={{ paddingLeft: `${policy.min_battery_pct}%` }}>
          {policy.enabled
            ? tr(`Protection acts at ${policy.min_battery_pct}%`, `Proteksi bertindak di ${policy.min_battery_pct}%`)
            : tr(`Limit ${policy.min_battery_pct}%, protection is off`, `Batas ${policy.min_battery_pct}%, proteksi sedang mati`)}
        </p>
      </Panel>

      <Panel
        title={tr('Battery test', 'Tes baterai')}
        aside={
          <Button variant="primary" disabled={testing || live.mode !== 'online'} onClick={() => setAsking(true)}>
            {testing ? tr(`Running for ${seconds(Math.round(live.test_secs ?? 0))}`, `Berjalan ${seconds(Math.round(live.test_secs ?? 0))}`) : tr('Test now', 'Tes sekarang')}
          </Button>
        }
      >
        {error && (
          <p role="alert" className="mb-3 text-bad">
            {error}
          </p>
        )}
        <Rows
          items={[
            [tr('Last result', 'Hasil terakhir'), test ? eventTitle(test.event_type) : never],
            [tr('Last test', 'Tanggal tes terakhir'), test ? longDay(new Date(test.timestamp * 1000)) : never],
            [tr('Next automatic test', 'Tes otomatis berikutnya'), nextTest],
          ]}
        />
      </Panel>

      <div className="grid grid-cols-2 items-start gap-5">
        <Panel title={tr('Battery condition', 'Kondisi baterai')}>
          <Rows
            items={[
              [tr('Age', 'Umur'), months == null ? unknown : age(months)],
              [tr('Installed', 'Dipasang'), day(installed)],
              [tr('Voltage now', 'Tegangan sekarang'), r?.battery_v == null ? unreadable() : `${dec1(r.battery_v)} V`],
              [tr('Nominal voltage', 'Tegangan standar'), volts(d?.battery_nominal_v)],
              [tr('UPS report', 'Laporan UPS'), r == null ? unreadable() : r.need_replace ? tr('needs replacing', 'perlu diganti') : tr('good', 'baik')],
            ]}
          />
        </Panel>
        <Panel title={tr('Device', 'Perangkat')}>
          <Rows
            items={[
              ['Model', d?.model ?? unreadable()],
              [tr('Serial number', 'Nomor seri'), d?.serial || unreadable()],
              ['Firmware', d?.firmware || unreadable()],
              [tr('Made on', 'Dibuat'), day(d?.made_on)],
              [
                tr('Switches to battery', 'Pindah ke baterai'),
                d?.transfer_low && d.transfer_high
                  ? tr(`below ${int(d.transfer_low)} V or above ${int(d.transfer_high)} V`, `di bawah ${int(d.transfer_low)} V atau di atas ${int(d.transfer_high)} V`)
                  : unreadable(),
              ],
              [tr('Last switch to battery', 'Terakhir pakai baterai'), causeText(r?.last_cause)],
              [tr('Sensitivity', 'Kepekaan'), d?.sensitivity ? sensitivity[d.sensitivity] : unreadable()],
            ]}
          />
        </Panel>
      </div>

      <Confirm
        open={asking}
        title={tr('Test the battery now?', 'Tes baterai sekarang?')}
        confirm={tr('Start test', 'Mulai tes')}
        onClose={() => setAsking(false)}
        onConfirm={() => {
          setError(null)
          api.startTest().catch((e) => setError(String(e)))
        }}
      >
        {tr(
          'The UPS runs the PC on battery for about 15 seconds, then returns to grid power. If the battery is weak, the PC may lose power suddenly. Save your work first.',
          'UPS memindahkan PC ke baterai sekitar 15 detik, lalu kembali ke PLN. Kalau baterainya sudah lemah, PC bisa mati mendadak. Simpan pekerjaan dulu.',
        )}
      </Confirm>
    </div>
  )
}
