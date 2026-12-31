import { useCallback, useEffect, useState } from 'react'
import { api } from './api'
import { appendSample } from './stats'
import type { EnergyReport, Live, Policy, PowerEvent, Sample, Snapshot } from './types'

export interface AppData {
  live: Live
  history: Sample[]
  policy: Policy
  setPolicy: (p: Policy) => void
  autostart: boolean
  setAutostart: (v: boolean) => void
  events: PowerEvent[]
  reloadEvents: () => void
  meta: Pick<Snapshot, 'demo' | 'version' | 'data_dir'>
}

export function useAppData(): { data: AppData | null; error: string | null } {
  const [snap, setSnap] = useState<Snapshot | null>(null)
  const [events, setEvents] = useState<PowerEvent[]>([])
  const [error, setError] = useState<string | null>(null)

  const reloadEvents = useCallback(() => {
    api.events().then(setEvents, (e) => setError(String(e)))
  }, [])

  useEffect(() => {
    let alive = true
    const offs: (() => void)[] = []
    const on: typeof api.listen = async (event, fn) => {
      const off = await api.listen(event, fn)
      if (alive) offs.push(off)
      else off()
      return off
    }
    const start = async () => {
      await on('live', (live) =>
        setSnap((s) => {
          if (!s) return s
          return { ...s, live, history: appendSample(s.history, live) }
        }),
      )
      await on('policy-changed', (policy) => setSnap((s) => s && { ...s, policy }))
      await on('events-changed', reloadEvents)
      const first = await api.snapshot()
      if (!alive) return
      setSnap(first)
      reloadEvents()
    }
    start().catch((e) => alive && setError(String(e)))
    return () => {
      alive = false
      offs.forEach((off) => off())
    }
  }, [reloadEvents])

  if (!snap) return { data: null, error }
  return {
    error,
    data: {
      live: snap.live,
      history: snap.history,
      policy: snap.policy,
      setPolicy: (policy) => setSnap((s) => s && { ...s, policy }),
      autostart: snap.autostart,
      setAutostart: (autostart) => setSnap((s) => s && { ...s, autostart }),
      events,
      reloadEvents,
      meta: { demo: snap.demo, version: snap.version, data_dir: snap.data_dir },
    },
  }
}

export function useEnergy() {
  const [report, setReport] = useState<EnergyReport | null>(null)
  const reload = useCallback(() => void api.energy().then(setReport, () => {}), [])
  useEffect(() => {
    reload()
    const id = setInterval(reload, 15_000)
    return () => clearInterval(id)
  }, [reload])
  return { report, reload }
}
