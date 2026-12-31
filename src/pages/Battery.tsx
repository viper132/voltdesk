import { useState } from 'react'
import { api } from '../lib/api'
import { age, dec1, int, longDay, monthsSince, parseDay } from '../lib/format'
import { lastTest } from '../lib/stats'
import { causeText, eventTitle } from '../lib/status'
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
    : 'mati'
  const day = (s: string | null | undefined) => (s ? longDay(parseDay(s)) : 'tidak diketahui')
  const volts = (v: number | null | undefined) => (v == null ? 'tidak terbaca' : `${int(v)} V`)

  return (
    <div className="space-y-5">
      <h1 className="text-2xl font-semibold tracking-[-0.02em]">Baterai</h1>

      {r?.need_replace && <Notice tone="bad">UPS melaporkan baterainya lemah dan perlu diganti.</Notice>}
      {!r?.need_replace && months != null && months >= 34 && (
        <Notice tone="warn">
          Umur baterai sudah {age(months)}. Baterai UPS umumnya perlu diganti setelah 3 sampai 5 tahun, jadi perhatikan hasil tesnya.
        </Notice>
      )}

      <Panel>
        <div className="flex items-end justify-between gap-6">
          <p className="text-[40px] leading-none font-semibold tracking-[-0.03em]">
            {int(r?.battery_pct)}
            <span className="ml-1 text-xl text-soft">%</span>
          </p>
          <p className="text-right text-[15px]">
            {r?.runtime_min == null ? 'Sisa waktu tidak terbaca' : `Cukup untuk ${int(r.runtime_min)} menit dengan beban sekarang`}
          </p>
        </div>
        <div className="relative mt-5 h-4 rounded bg-sunken">
          <div className={`h-full rounded transition-[width] duration-500 ${low ? 'bg-bad' : 'bg-ok'}`} style={{ width: `${pct}%` }} />
          <span className="absolute -inset-y-1.5 w-0.5 bg-ink" style={{ left: `${policy.min_battery_pct}%` }} />
        </div>
        <p className="mt-3 text-[13px] text-soft" style={{ paddingLeft: `${policy.min_battery_pct}%` }}>
          {policy.enabled ? `Proteksi bertindak di ${policy.min_battery_pct}%` : `Batas ${policy.min_battery_pct}%, proteksi sedang mati`}
        </p>
      </Panel>

      <Panel
        title="Tes baterai"
        aside={
          <Button variant="primary" disabled={testing || live.mode !== 'online'} onClick={() => setAsking(true)}>
            {testing ? `Berjalan ${int(live.test_secs)} detik` : 'Tes sekarang'}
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
            ['Hasil terakhir', test ? (eventTitle[test.event_type] ?? test.event_type) : 'belum pernah'],
            ['Tanggal tes terakhir', test ? longDay(new Date(test.timestamp * 1000)) : 'belum pernah'],
            ['Tes otomatis berikutnya', nextTest],
          ]}
        />
      </Panel>

      <div className="grid grid-cols-2 items-start gap-5">
        <Panel title="Kondisi baterai">
          <Rows
            items={[
              ['Umur', months == null ? 'tidak diketahui' : age(months)],
              ['Dipasang', day(installed)],
              ['Tegangan sekarang', r?.battery_v == null ? 'tidak terbaca' : `${dec1(r.battery_v)} V`],
              ['Tegangan standar', volts(d?.battery_nominal_v)],
              ['Laporan UPS', r == null ? 'tidak terbaca' : r.need_replace ? 'perlu diganti' : 'baik'],
            ]}
          />
        </Panel>
        <Panel title="Perangkat">
          <Rows
            items={[
              ['Model', d?.model ?? 'tidak terbaca'],
              ['Nomor seri', d?.serial || 'tidak terbaca'],
              ['Firmware', d?.firmware || 'tidak terbaca'],
              ['Dibuat', day(d?.made_on)],
              ['Pindah ke baterai', d?.transfer_low && d.transfer_high ? `di bawah ${int(d.transfer_low)} V atau di atas ${int(d.transfer_high)} V` : 'tidak terbaca'],
              ['Terakhir pakai baterai', causeText(r?.last_cause)],
              ['Kepekaan', d?.sensitivity ?? 'tidak terbaca'],
            ]}
          />
        </Panel>
      </div>

      <Confirm
        open={asking}
        title="Tes baterai sekarang?"
        confirm="Mulai tes"
        onClose={() => setAsking(false)}
        onConfirm={() => {
          setError(null)
          api.startTest().catch((e) => setError(String(e)))
        }}
      >
        UPS memindahkan PC ke baterai sekitar 15 detik, lalu kembali ke PLN. Kalau baterainya sudah lemah, PC bisa mati mendadak. Simpan
        pekerjaan dulu.
      </Confirm>
    </div>
  )
}
