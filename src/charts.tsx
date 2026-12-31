import { useLayoutEffect, useMemo, useRef, useState } from 'react'
import { clock, int, kwh, longDay, parseDay, plain, shortDay } from './lib/format'
import { tr } from './lib/lang'
import { niceScale, outageSpans, type lastDays } from './lib/stats'
import type { Sample } from './lib/types'

function useWidth() {
  const ref = useRef<HTMLDivElement>(null)
  const [width, setWidth] = useState(0)
  useLayoutEffect(() => {
    const el = ref.current
    if (!el) return
    const ro = new ResizeObserver(([e]) => setWidth(Math.floor(e!.contentRect.width)))
    ro.observe(el)
    return () => ro.disconnect()
  }, [])
  return [ref, width] as const
}

const LEFT = 40
const TOP = 8

interface TraceProps {
  samples: Sample[]
  field: 'w' | 'v'
  from: number
  to: number
  height: number
  color: string
  unit: string
  title: string
  floor?: number
  hover: number | null
  onHover: (t: number | null) => void
  axis?: boolean
}

export function Trace({ samples, field, from, to, height, color, unit, title, floor, hover, onHover, axis }: TraceProps) {
  const [ref, width] = useWidth()
  const bottom = axis ? 22 : 6
  const plotW = Math.max(width - LEFT, 1)
  const plotH = height - TOP - bottom

  const { path, scale, spans } = useMemo(() => {
    const seen = samples.filter((s) => s.t >= from)
    const values = seen.map((s) => s[field]).filter((v) => v != null)
    const lo = floor ?? (values.length ? Math.min(...values) - 2 : 0)
    const hi = values.length ? Math.max(...values) * (floor === 0 ? 1.08 : 1) + (floor === 0 ? 0 : 2) : lo + 10
    const scale = niceScale(lo, hi)
    let path = ''
    let prev = 0
    for (const s of seen) {
      const v = s[field]
      if (v == null) {
        prev = 0
        continue
      }
      const x = LEFT + ((s.t - from) / (to - from)) * plotW
      const y = TOP + (1 - (v - scale.lo) / (scale.hi - scale.lo)) * plotH
      path += `${prev && s.t - prev < 9000 ? 'L' : 'M'}${x.toFixed(1)} ${y.toFixed(1)}`
      prev = s.t
    }
    return { path, scale, spans: outageSpans(seen) }
  }, [samples, field, from, to, floor, plotW, plotH])

  const x = (t: number) => LEFT + ((t - from) / (to - from)) * plotW
  const y = (v: number) => TOP + (1 - (v - scale.lo) / (scale.hi - scale.lo)) * plotH

  const near = useMemo(() => {
    if (hover == null) return null
    let best: Sample | null = null
    for (const s of samples) if (s.t >= from && (!best || Math.abs(s.t - hover) < Math.abs(best.t - hover))) best = s
    return best && Math.abs(best.t - hover) < (to - from) / 25 ? best : null
  }, [hover, samples, from, to])
  const latest = samples.at(-1)
  const shown = near ?? latest
  const value = shown?.[field]

  return (
    <div>
      <div className="flex items-baseline justify-between">
        <h3 className="text-soft">{title}</h3>
        <p className="font-medium">
          {near && <span className="mr-2 font-normal text-soft">{clock(near.t, true)}</span>}
          {value == null ? (shown && !shown.ac ? tr('outage', 'padam') : tr('no data', 'tidak ada data')) : `${int(value)} ${unit}`}
        </p>
      </div>
      <div
        ref={ref}
        style={{ height }}
        onPointerMove={(e) => {
          const px = e.clientX - e.currentTarget.getBoundingClientRect().left
          onHover(px < LEFT ? null : from + ((px - LEFT) / plotW) * (to - from))
        }}
        onPointerLeave={() => onHover(null)}
      >
        {width > 0 && (
          <svg width={width} height={height} role="img" aria-label={tr(`${title} chart`, `Grafik ${title}`)} className="block">
            {spans.map((s) => (
              <rect key={s.from} x={x(s.from)} y={TOP} width={Math.max(x(s.to) - x(s.from), 2)} height={plotH} fill="var(--warn)" opacity={0.18} />
            ))}
            {scale.marks.map((m) => (
              <g key={m}>
                <line x1={LEFT} x2={width} y1={y(m)} y2={y(m)} stroke="var(--rule)" />
                <text x={LEFT - 8} y={y(m) + 4} textAnchor="end" fontSize={11} fill="var(--soft)">
                  {int(m)}
                </text>
              </g>
            ))}
            <path d={path} fill="none" stroke={color} strokeWidth={1.75} strokeLinejoin="round" strokeLinecap="round" />
            {near && (
              <>
                <line x1={x(near.t)} x2={x(near.t)} y1={TOP} y2={TOP + plotH} stroke="var(--edge)" />
                {near[field] != null && <circle cx={x(near.t)} cy={y(near[field]!)} r={3.5} fill={color} stroke="var(--panel)" strokeWidth={1.5} />}
              </>
            )}
            {axis &&
              [0, 0.25, 0.5, 0.75, 1].map((f) => (
                <text
                  key={f}
                  x={LEFT + f * plotW}
                  y={height - 4}
                  fontSize={11}
                  fill="var(--soft)"
                  textAnchor={f === 0 ? 'start' : f === 1 ? 'end' : 'middle'}
                >
                  {clock(from + f * (to - from))}
                </text>
              ))}
          </svg>
        )}
      </div>
    </div>
  )
}

export function DayBars({ days, money }: { days: ReturnType<typeof lastDays>; money: (v: number) => string }) {
  const [ref, width] = useWidth()
  const [hover, setHover] = useState<number | null>(null)
  const height = 220
  const bottom = 24
  const plotH = height - TOP - bottom
  const { hi, marks } = niceScale(0, Math.max(...days.map((d) => d.record?.kwh ?? 0), 1))
  const slot = Math.max(width - LEFT, 1) / days.length
  const bar = Math.max(slot - Math.max(slot * 0.28, 2), 1)
  const every = slot > 34 ? 2 : slot > 20 ? 4 : 7
  const active = days[hover ?? -1] ?? days.at(-1)!
  const r = active.record

  return (
    <div>
      <p className="mb-2 flex flex-wrap gap-x-5">
        <span className="font-medium">{longDay(parseDay(active.date))}</span>
        {r ? (
          <>
            <span>{kwh(r.kwh)} kWh</span>
            <span>{money(r.cost)}</span>
            <span className="text-soft">{tr('peak', 'puncak')} {int(r.peak_watts)} W</span>
          </>
        ) : (
          <span className="text-soft">{tr('no record', 'tidak ada catatan')}</span>
        )}
      </p>
      <div ref={ref} style={{ height }} onPointerLeave={() => setHover(null)}>
        {width > 0 && (
          <svg width={width} height={height} role="img" aria-label={tr('Energy use per day', 'Pemakaian listrik per hari')} className="block">
            {marks.map((m) => {
              const y = TOP + (1 - m / hi) * plotH
              return (
                <g key={m}>
                  <line x1={LEFT} x2={width} y1={y} y2={y} stroke="var(--rule)" />
                  <text x={LEFT - 8} y={y + 4} textAnchor="end" fontSize={11} fill="var(--soft)">
                    {plain(m)}
                  </text>
                </g>
              )
            })}
            {days.map((d, i) => {
              const h = ((d.record?.kwh ?? 0) / hi) * plotH
              const last = i === days.length - 1
              return (
                <g key={d.date} onPointerEnter={() => setHover(i)}>
                  <rect x={LEFT + i * slot} y={TOP} width={slot} height={plotH} fill="transparent" />
                  <rect
                    x={LEFT + i * slot + (slot - bar) / 2}
                    y={TOP + plotH - h}
                    width={bar}
                    height={h}
                    rx={Math.min(2, bar / 2)}
                    fill="var(--ok)"
                    opacity={hover === i || (hover == null && last) ? 1 : 0.55}
                  />
                  {(days.length - 1 - i) % every === 0 && (
                    <text x={LEFT + (i + 0.5) * slot} y={height - 5} fontSize={11} fill="var(--soft)" textAnchor={last ? 'end' : 'middle'} dx={last ? slot / 2 : 0}>
                      {shortDay(parseDay(d.date))}
                    </text>
                  )}
                </g>
              )
            })}
          </svg>
        )}
      </div>
    </div>
  )
}
