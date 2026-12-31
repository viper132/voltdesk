import { useMemo, useState, type ReactNode } from 'react'
import { Trace } from '../charts'
import { api } from '../lib/api'
import { clock, dec1, duration, int, kwh, longDay, minutes, money } from '../lib/format'
import { tr } from '../lib/lang'
import { dayKey, lastOutage, lastTest } from '../lib/stats'
import { eventTitle, headline, protection, toneText, unreadable } from '../lib/status'
import { useEnergy, type AppData } from '../lib/store'
import type { Live } from '../lib/types'
import { Button, Notice, Panel, Rows, Segmented } from '../ui'

function Node({ name, value, unit, note, dim, tone = '' }: { name: string; value: string; unit?: string; note: string; dim?: boolean; tone?: string }) {
  return (
    <div className={dim ? 'opacity-55' : ''}>
      <p className="font-medium">{name}</p>
      <p className={`text-[30px] leading-9 font-semibold tracking-[-0.02em] whitespace-nowrap ${tone}`}>
        {value}
        {unit && <span className="ml-1 text-base font-medium tracking-normal text-soft">{unit}</span>}
      </p>
      <p className="text-[13px] whitespace-nowrap text-soft">{note}</p>
    </div>
  )
}

function Wire({ axis, live, color, reverse, className }: { axis: 'x' | 'y'; live: boolean; color: string; reverse?: boolean; className: string }) {
  return <div className={`wire rounded-full ${className}`} data-axis={axis} data-live={live} data-reverse={reverse} style={{ '--wire': color } as React.CSSProperties} />
}

function voltageNote(v: number | null | undefined) {
  if (v == null) return tr('voltage not available', 'tegangan tidak terbaca')
  if (v < 198) return tr('low voltage', 'tegangan rendah')
  if (v > 242) return tr('high voltage', 'tegangan tinggi')
  return tr('normal voltage', 'tegangan normal')
}

/** Diagram satu garis: dari mana PC mendapat listrik saat ini. */
function PowerPath({ live, minBattery }: { live: Live; minBattery: number }) {
  const r = live.reading
  const known = r != null
  const grid = known && r.ac_present
  const battery = known && !r.ac_present
  const charging = grid && (r.battery_pct ?? 100) < 100
  const max = live.device?.max_w
  return (
    <section aria-label={tr('Power flow', 'Aliran listrik')} className="rounded-lg border border-rule bg-panel px-6 py-5">
      <div className="grid grid-cols-[auto_minmax(40px,1fr)_auto_minmax(40px,1fr)_auto] items-center gap-x-6">
        <Node
          name={tr('Grid', 'PLN')}
          value={battery ? (live.mode === 'testing' ? tr('Off', 'Dilepas') : tr('Out', 'Padam')) : int(r?.line_v)}
          unit={battery ? undefined : 'V'}
          note={battery ? (live.mode === 'testing' ? tr('briefly, for the test', 'sementara, untuk tes') : tr('no voltage', 'tidak ada tegangan')) : voltageNote(r?.line_v)}
          dim={!known}
          tone={battery ? 'text-warn' : ''}
        />
        <Wire axis="x" live={grid} color="var(--ok)" className="h-[3px]" />
        <Node name="UPS" value={int(r?.load_pct)} unit="%" note={max ? tr(`of ${int(max)} W`, `dari ${int(max)} W`) : tr('capacity in use', 'kapasitas terpakai')} dim={!known} tone={r?.overload ? 'text-bad' : ''} />
        <Wire axis="x" live={known} color={battery ? 'var(--warn)' : 'var(--ok)'} className="h-[3px]" />
        <Node name={tr('PC and devices', 'PC dan perangkat')} value={int(r?.load_w)} unit="W" note={!known ? unreadable() : battery ? tr('on battery', 'memakai baterai') : tr('on grid power', 'memakai listrik PLN')} dim={!known} />

        <div className={`col-span-3 col-start-3 row-start-2 flex items-center gap-4 pt-3 ${known ? '' : 'opacity-55'}`}>
          <Wire axis="y" live={battery || charging} reverse={battery} color={battery ? 'var(--warn)' : 'var(--ok)'} className="h-12 w-[3px]" />
          <div className="flex-1">
            <p className="flex items-baseline justify-between gap-4">
              <span className="font-medium">
                {tr('Battery', 'Baterai')} <span className={battery ? 'text-warn' : ''}>{int(r?.battery_pct)}%</span>
              </span>
              <span className="text-[13px] text-soft">
                {!known ? unreadable() : battery ? tr('in use', 'sedang dipakai') : charging ? tr('charging', 'sedang mengisi') : tr('standby', 'siaga')}
                {r?.runtime_min != null && tr(`, lasts ${minutes(Math.round(r.runtime_min))}`, `, cukup ${minutes(Math.round(r.runtime_min))}`)}
              </span>
            </p>
            <div className="relative mt-2 h-2 rounded-full bg-sunken" title={tr(`Protection limit: ${minBattery}%`, `Garis batas proteksi: ${minBattery}%`)}>
              <div className={`h-full rounded-full transition-[width] duration-500 ${battery ? 'bg-warn' : 'bg-ok'}`} style={{ width: `${r?.battery_pct ?? 0}%` }} />
              <span className="absolute -inset-y-1 w-0.5 bg-ink" style={{ left: `${minBattery}%` }} />
            </div>
          </div>
        </div>
      </div>
    </section>
  )
}

const ranges = () => [5, 15, 60].map((m) => [m, duration(m * 60)] as const)

function Charts({ data }: { data: AppData }) {
  const [range, setRange] = useState<number>(15)
  const [hover, setHover] = useState<number | null>(null)
  const to = Math.max(data.live.at, data.history.at(-1)?.t ?? 0) || Date.now()
  const shared = { samples: data.history, from: to - range * 60_000, to, hover, onHover: setHover }
  return (
    <Panel title={tr('Live chart', 'Grafik langsung')} aside={<Segmented label={tr('Time range', 'Rentang waktu')} value={range} options={ranges()} onChange={setRange} />}>
      <div className="space-y-4">
        <Trace {...shared} field="w" title={tr('Load', 'Beban')} unit="W" color="var(--ok)" floor={0} height={150} />
        <Trace {...shared} field="v" title={tr('Grid voltage', 'Tegangan PLN')} unit="V" color="var(--ink)" height={126} axis />
      </div>
    </Panel>
  )
}

export function Overview({ data, go }: { data: AppData; go: (page: 'protection' | 'battery') => void }) {
  const { live, policy, events, autostart, setAutostart, meta } = data
  const { report } = useEnergy()
  const [error, setError] = useState<string | null>(null)
  const h = headline(live)
  const guard = protection(live, policy)
  const today = report?.days.find((d) => d.date === dayKey(new Date()))
  const outage = useMemo(() => lastOutage(events), [events])
  const test = useMemo(() => lastTest(events), [events])
  const when = (ms: number) => `${longDay(new Date(ms))}, ${clock(ms)}`
  const hourly = live.reading?.load_w == null ? null : (live.reading.load_w / 1000) * policy.kwh_rate

  const facts: [string, ReactNode][] = [
    [tr('Energy today', 'Pemakaian hari ini'), `${kwh(today?.kwh ?? 0)} kWh`],
    [tr('Cost today', 'Biaya hari ini'), money(today?.cost ?? 0, policy)],
    [tr('Cost per hour now', 'Biaya per jam saat ini'), hourly == null ? unreadable() : money(hourly, policy)],
    [tr('Battery voltage', 'Tegangan baterai'), live.reading?.battery_v == null ? unreadable() : `${dec1(live.reading.battery_v)} V`],
  ]

  return (
    <div className="space-y-5">
      <header className="flex items-end justify-between gap-8">
        <div>
          <h1 className={`text-[28px] leading-9 font-semibold tracking-[-0.02em] ${h.tone === 'ok' ? '' : toneText[h.tone]}`}>{h.title}</h1>
          <p className="mt-1 text-[15px] text-soft">{h.detail}</p>
        </div>
        <button type="button" onClick={() => go('protection')} className="max-w-[340px] rounded-md text-right hover:underline">
          <span className={`block font-medium ${guard.ok ? 'text-ok' : 'text-bad'}`}>{guard.title}</span>
          <span className="block text-[13px] text-soft">{guard.detail}</span>
        </button>
      </header>

      {!autostart && !meta.demo && (
        <Notice
          tone="warn"
          action={
            <Button onClick={() => api.setAutostart(true).then(setAutostart, (e) => setError(String(e)))}>{tr('Start automatically', 'Nyalakan otomatis')}</Button>
          }
        >
          {error ??
            tr(
              'VoltDesk does not start with Windows yet, so the PC is unprotected after a restart.',
              'VoltDesk belum ikut menyala bersama Windows, jadi setelah restart PC tidak terlindungi.',
            )}
        </Notice>
      )}

      <PowerPath live={live} minBattery={policy.min_battery_pct} />

      <div className="grid gap-5 lg:grid-cols-[minmax(0,1fr)_300px]">
        <Charts data={data} />
        <div className="space-y-5">
          <Panel title={tr('Right now', 'Sekarang')}>
            <Rows items={facts} />
          </Panel>
          <Panel title={tr('Last time', 'Terakhir kali')}>
            <div className="space-y-3">
              <div>
                <p className="font-medium">{outage
                    ? tr(`Outage of ${duration(outage.secs)}`, `Padam ${duration(outage.secs)}`)
                    : tr('No outage recorded yet', 'Belum pernah tercatat padam')}</p>
                {outage && <p className="text-[13px] text-soft">{when(outage.at)}</p>}
              </div>
              <button type="button" onClick={() => go('battery')} className="block text-left hover:underline">
                <span className="block font-medium">{test ? eventTitle(test.event_type) : tr('Battery never tested', 'Baterai belum pernah dites')}</span>
                {test && <span className="block text-[13px] text-soft">{when(test.timestamp * 1000)}</span>}
              </button>
            </div>
          </Panel>
        </div>
      </div>
    </div>
  )
}
