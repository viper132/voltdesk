import { useState } from 'react'
import { DayBars } from '../charts'
import { api } from '../lib/api'
import { int, kwh, monthName, parseDay, rupiah } from '../lib/format'
import { byMonth, dailyAverage, dayKey, daysInMonth, lastDays } from '../lib/stats'
import { useEnergy, type AppData } from '../lib/store'
import { Button, Panel, Segmented } from '../ui'

function Figure({ label, value, note }: { label: string; value: string; note: string }) {
  return (
    <div className="px-5 first:pl-0">
      <p className="text-soft">{label}</p>
      <p className="mt-0.5 text-2xl font-semibold tracking-[-0.015em]">{value}</p>
      <p className="text-[13px] text-soft">{note}</p>
    </div>
  )
}

export function Energy({ data }: { data: AppData }) {
  const { report, reload } = useEnergy()
  const [count, setCount] = useState<number>(30)
  if (!report) return null
  const months = byMonth(report.days)
  const thisKey = dayKey(new Date()).slice(0, 7)
  const now = months.find((m) => m.key === thisKey)
  const perDay = dailyAverage(report.days, dayKey(new Date()))
  const forecast = perDay * daysInMonth(thisKey)
  const rate = data.policy.kwh_rate_idr

  return (
    <div className="space-y-5">
      <header>
        <h1 className="text-2xl font-semibold tracking-[-0.02em]">Energi</h1>
        <p className="mt-1 text-soft">Hanya perangkat yang tersambung ke UPS, dan hanya selama VoltDesk berjalan.</p>
      </header>

      <div className="grid grid-cols-3 divide-x divide-rule rounded-lg border border-rule bg-panel p-5">
        <Figure label="Bulan ini" value={rupiah(now?.cost ?? 0)} note={`${kwh(now?.kwh ?? 0)} kWh dalam ${now?.days ?? 0} hari tercatat`} />
        <Figure label="Perkiraan sebulan penuh" value={rupiah(forecast * rate)} note={`dari rata-rata ${kwh(perDay)} kWh per hari`} />
        <Figure label="Sejak pertama dicatat" value={`${kwh(report.lifetime_kwh)} kWh`} note={`sekitar ${rupiah(report.lifetime_kwh * rate)} dengan tarif sekarang`} />
      </div>

      <Panel
        title="Pemakaian per hari (kWh)"
        aside={
          <Segmented
            label="Jumlah hari"
            value={count}
            options={[
              [14, '14 hari'],
              [30, '30 hari'],
              [90, '90 hari'],
            ]}
            onChange={setCount}
          />
        }
      >
        <DayBars days={lastDays(report.days, count)} />
      </Panel>

      <Panel title="Per bulan">
        <table className="w-full text-right">
          <thead className="text-soft">
            <tr>
              <th className="pb-2 text-left font-normal">Bulan</th>
              <th className="pb-2 font-normal">Pemakaian</th>
              <th className="pb-2 font-normal">Biaya</th>
              <th className="pb-2 font-normal">Beban puncak</th>
              <th className="pb-2 font-normal">Hari tercatat</th>
            </tr>
          </thead>
          <tbody>
            {months.map((m) => (
              <tr key={m.key} className="border-t border-rule">
                <td className="py-2.5 text-left font-medium">{monthName(parseDay(`${m.key}-01`))}</td>
                <td>{kwh(m.kwh)} kWh</td>
                <td>{rupiah(m.cost)}</td>
                <td>{int(m.peak)} W</td>
                <td>{m.days}</td>
              </tr>
            ))}
          </tbody>
        </table>
        {months.length === 0 && <p className="border-t border-rule pt-3 text-soft">Catatan mulai terisi begitu UPS terbaca.</p>}
      </Panel>

      <Panel
        title="Rentang tegangan PLN"
        aside={<Button onClick={() => api.resetVoltageRange().then(reload)}>Mulai catat ulang</Button>}
      >
        <p>
          {report.min_v == null || report.max_v == null
            ? 'Belum ada catatan tegangan.'
            : `Paling rendah ${int(report.min_v)} V, paling tinggi ${int(report.max_v)} V.`}
        </p>
      </Panel>
    </div>
  )
}
