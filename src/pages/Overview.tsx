import { useMemo, useState, type ReactNode } from 'react'
import { Trace } from '../charts'
import { api } from '../lib/api'
import { clock, dec1, duration, int, kwh, longDay, rupiah } from '../lib/format'
import { dayKey, lastOutage, lastTest } from '../lib/stats'
import { eventTitle, headline, protection, toneText } from '../lib/status'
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
  if (v == null) return 'tegangan tidak terbaca'
  if (v < 198) return 'tegangan rendah'
  if (v > 242) return 'tegangan tinggi'
  return 'tegangan normal'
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
    <section aria-label="Aliran listrik" className="rounded-lg border border-rule bg-panel px-6 py-5">
      <div className="grid grid-cols-[auto_minmax(40px,1fr)_auto_minmax(40px,1fr)_auto] items-center gap-x-6">
        <Node
          name="PLN"
          value={battery ? (live.mode === 'testing' ? 'Dilepas' : 'Padam') : int(r?.line_v)}
          unit={battery ? undefined : 'V'}
          note={battery ? (live.mode === 'testing' ? 'sementara, untuk tes' : 'tidak ada tegangan') : voltageNote(r?.line_v)}
          dim={!known}
          tone={battery ? 'text-warn' : ''}
        />
        <Wire axis="x" live={grid} color="var(--ok)" className="h-[3px]" />
        <Node name="UPS" value={int(r?.load_pct)} unit="%" note={max ? `dari ${int(max)} W` : 'kapasitas terpakai'} dim={!known} tone={r?.overload ? 'text-bad' : ''} />
        <Wire axis="x" live={known} color={battery ? 'var(--warn)' : 'var(--ok)'} className="h-[3px]" />
        <Node name="PC dan perangkat" value={int(r?.load_w)} unit="W" note={!known ? 'tidak terbaca' : battery ? 'memakai baterai' : 'memakai listrik PLN'} dim={!known} />

        <div className={`col-span-3 col-start-3 row-start-2 flex items-center gap-4 pt-3 ${known ? '' : 'opacity-55'}`}>
          <Wire axis="y" live={battery || charging} reverse={battery} color={battery ? 'var(--warn)' : 'var(--ok)'} className="h-12 w-[3px]" />
          <div className="flex-1">
            <p className="flex items-baseline justify-between gap-4">
              <span className="font-medium">
                Baterai <span className={battery ? 'text-warn' : ''}>{int(r?.battery_pct)}%</span>
              </span>
              <span className="text-[13px] text-soft">
                {!known ? 'tidak terbaca' : battery ? 'sedang dipakai' : charging ? 'sedang mengisi' : 'siaga'}
                {r?.runtime_min != null && `, cukup ${int(r.runtime_min)} menit`}
              </span>
            </p>
            <div className="relative mt-2 h-2 rounded-full bg-sunken" title={`Garis batas proteksi: ${minBattery}%`}>
              <div className={`h-full rounded-full transition-[width] duration-500 ${battery ? 'bg-warn' : 'bg-ok'}`} style={{ width: `${r?.battery_pct ?? 0}%` }} />
              <span className="absolute -inset-y-1 w-0.5 bg-ink" style={{ left: `${minBattery}%` }} />
            </div>
          </div>
        </div>
      </div>
    </section>
  )
}

const RANGES = [
  [5, '5 menit'],
  [15, '15 menit'],
  [60, '1 jam'],
] as const

function Charts({ data }: { data: AppData }) {
  const [range, setRange] = useState<number>(15)
  const [hover, setHover] = useState<number | null>(null)
  const to = Math.max(data.live.at, data.history.at(-1)?.t ?? 0) || Date.now()
  const shared = { samples: data.history, from: to - range * 60_000, to, hover, onHover: setHover }
  return (
    <Panel title="Grafik langsung" aside={<Segmented label="Rentang waktu" value={range} options={RANGES} onChange={setRange} />}>
      <div className="space-y-4">
        <Trace {...shared} field="w" title="Beban" unit="W" color="var(--ok)" floor={0} height={150} />
        <Trace {...shared} field="v" title="Tegangan PLN" unit="V" color="var(--ink)" height={126} axis />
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
  const hourly = live.reading?.load_w == null ? null : (live.reading.load_w / 1000) * policy.kwh_rate_idr

  const facts: [string, ReactNode][] = [
    ['Pemakaian hari ini', `${kwh(today?.kwh ?? 0)} kWh`],
    ['Biaya hari ini', rupiah(today?.cost_idr ?? 0)],
    ['Biaya per jam saat ini', hourly == null ? 'tidak terbaca' : rupiah(hourly)],
    ['Tegangan baterai', live.reading?.battery_v == null ? 'tidak terbaca' : `${dec1(live.reading.battery_v)} V`],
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
            <Button onClick={() => api.setAutostart(true).then(setAutostart, (e) => setError(String(e)))}>Nyalakan otomatis</Button>
          }
        >
          {error ?? 'VoltDesk belum ikut menyala bersama Windows, jadi setelah restart PC tidak terlindungi.'}
        </Notice>
      )}

      <PowerPath live={live} minBattery={policy.min_battery_pct} />

      <div className="grid gap-5 lg:grid-cols-[minmax(0,1fr)_300px]">
        <Charts data={data} />
        <div className="space-y-5">
          <Panel title="Sekarang">
            <Rows items={facts} />
          </Panel>
          <Panel title="Terakhir kali">
            <div className="space-y-3">
              <div>
                <p className="font-medium">{outage ? `Padam ${duration(outage.secs)}` : 'Belum pernah tercatat padam'}</p>
                {outage && <p className="text-[13px] text-soft">{when(outage.at)}</p>}
              </div>
              <button type="button" onClick={() => go('battery')} className="block text-left hover:underline">
                <span className="block font-medium">{test ? (eventTitle[test.event_type] ?? 'Tes baterai') : 'Baterai belum pernah dites'}</span>
                {test && <span className="block text-[13px] text-soft">{when(test.timestamp * 1000)}</span>}
              </button>
            </div>
          </Panel>
        </div>
      </div>
    </div>
  )
}
