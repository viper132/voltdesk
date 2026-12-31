import { useState } from 'react'
import { DayBars } from '../charts'
import { api } from '../lib/api'
import { days, int, kwh, money as format, monthName, parseDay } from '../lib/format'
import { tr } from '../lib/lang'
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
  const { policy } = data
  const rate = policy.kwh_rate
  const money = (v: number) => format(v, policy)

  return (
    <div className="space-y-5">
      <header>
        <h1 className="text-2xl font-semibold tracking-[-0.02em]">{tr('Energy', 'Energi')}</h1>
        <p className="mt-1 text-soft">
          {tr(
            'Only devices plugged into the UPS, and only while VoltDesk is running.',
            'Hanya perangkat yang tersambung ke UPS, dan hanya selama VoltDesk berjalan.',
          )}
        </p>
      </header>

      <div className="grid grid-cols-3 divide-x divide-rule rounded-lg border border-rule bg-panel p-5">
        <Figure label={tr('This month', 'Bulan ini')} value={money(now?.cost ?? 0)} note={tr(`${kwh(now?.kwh ?? 0)} kWh over ${days(now?.days ?? 0)} recorded`, `${kwh(now?.kwh ?? 0)} kWh dalam ${now?.days ?? 0} hari tercatat`)} />
        <Figure label={tr('Full month estimate', 'Perkiraan sebulan penuh')} value={money(forecast * rate)} note={tr(`from an average of ${kwh(perDay)} kWh per day`, `dari rata-rata ${kwh(perDay)} kWh per hari`)} />
        <Figure label={tr('Since first recorded', 'Sejak pertama dicatat')} value={`${kwh(report.lifetime_kwh)} kWh`} note={tr(`about ${money(report.lifetime_kwh * rate)} at the current rate`, `sekitar ${money(report.lifetime_kwh * rate)} dengan tarif sekarang`)} />
      </div>

      <Panel
        title={tr('Energy per day (kWh)', 'Pemakaian per hari (kWh)')}
        aside={
          <Segmented
            label={tr('Number of days', 'Jumlah hari')}
            value={count}
            options={[14, 30, 90].map((n) => [n, days(n)] as const)}
            onChange={setCount}
          />
        }
      >
        <DayBars days={lastDays(report.days, count)} money={money} />
      </Panel>

      <Panel title={tr('Per month', 'Per bulan')}>
        <table className="w-full text-right">
          <thead className="text-soft">
            <tr>
              <th className="pb-2 text-left font-normal">{tr('Month', 'Bulan')}</th>
              <th className="pb-2 font-normal">{tr('Energy', 'Pemakaian')}</th>
              <th className="pb-2 font-normal">{tr('Cost', 'Biaya')}</th>
              <th className="pb-2 font-normal">{tr('Peak load', 'Beban puncak')}</th>
              <th className="pb-2 font-normal">{tr('Days recorded', 'Hari tercatat')}</th>
            </tr>
          </thead>
          <tbody>
            {months.map((m) => (
              <tr key={m.key} className="border-t border-rule">
                <td className="py-2.5 text-left font-medium">{monthName(parseDay(`${m.key}-01`))}</td>
                <td>{kwh(m.kwh)} kWh</td>
                <td>{money(m.cost)}</td>
                <td>{int(m.peak)} W</td>
                <td>{m.days}</td>
              </tr>
            ))}
          </tbody>
        </table>
        {months.length === 0 && <p className="border-t border-rule pt-3 text-soft">{tr('Records appear once the UPS can be read.', 'Catatan mulai terisi begitu UPS terbaca.')}</p>}
      </Panel>

      <Panel
        title={tr('Grid voltage range', 'Rentang tegangan PLN')}
        aside={<Button onClick={() => api.resetVoltageRange().then(reload)}>{tr('Start over', 'Mulai catat ulang')}</Button>}
      >
        <p>
          {report.min_v == null || report.max_v == null
            ? tr('No voltage recorded yet.', 'Belum ada catatan tegangan.')
            : tr(`Lowest ${int(report.min_v)} V, highest ${int(report.max_v)} V.`, `Paling rendah ${int(report.min_v)} V, paling tinggi ${int(report.max_v)} V.`)}
        </p>
      </Panel>
    </div>
  )
}
