import { useState } from 'react'
import { api } from './lib/api'
import { duration } from './lib/format'
import { setLang, tr } from './lib/lang'
import { actionVerb, headline, toneFill } from './lib/status'
import { useAppData, type AppData } from './lib/store'
import { Battery } from './pages/Battery'
import { Energy } from './pages/Energy'
import { History } from './pages/History'
import { Overview } from './pages/Overview'
import { Protection } from './pages/Protection'
import { Settings } from './pages/Settings'
import { Button, Confirm } from './ui'

const pages = () =>
  [
    ['overview', tr('Overview', 'Ringkasan')],
    ['energy', tr('Energy', 'Energi')],
    ['battery', tr('Battery', 'Baterai')],
    ['protection', tr('Protection', 'Proteksi')],
    ['history', tr('History', 'Riwayat')],
    ['settings', tr('Settings', 'Pengaturan')],
  ] as const
type Page = ReturnType<typeof pages>[number][0]

function Sidebar({ page, go, data }: { page: Page; go: (p: Page) => void; data: AppData }) {
  const [quitting, setQuitting] = useState(false)
  const { tone } = headline(data.live)
  return (
    <aside className="flex w-[220px] shrink-0 flex-col border-r border-rule px-3 py-5">
      <p className="px-3 text-[17px] font-semibold tracking-[-0.01em]">VoltDesk</p>
      <p className="mt-1 flex items-center gap-2 px-3 text-[13px] text-soft">
        <span className={`size-2 shrink-0 rounded-full ${toneFill[tone]}`} />
        <span className="truncate">{data.live.device?.model ?? tr('UPS not detected yet', 'UPS belum terbaca')}</span>
      </p>
      <nav className="mt-6 space-y-0.5">
        {pages().map(([id, label]) => (
          <button
            key={id}
            type="button"
            aria-current={page === id ? 'page' : undefined}
            onClick={() => go(id)}
            className="block h-9 w-full rounded-md px-3 text-left text-soft hover:bg-sunken hover:text-ink aria-[current]:bg-sunken aria-[current]:font-medium aria-[current]:text-ink"
          >
            {label}
          </button>
        ))}
      </nav>
      <div className="mt-auto flex items-center justify-between pl-3 text-[13px] text-soft">
        <span>{tr(`Version ${data.meta.version}`, `Versi ${data.meta.version}`)}</span>
        <button type="button" onClick={() => setQuitting(true)} className="h-8 rounded-md px-3 hover:bg-sunken hover:text-ink">
          {tr('Quit', 'Keluar')}
        </button>
      </div>
      <Confirm
        open={quitting}
        title={tr('Quit VoltDesk?', 'Keluar dari VoltDesk?')}
        confirm={tr('Quit', 'Keluar')}
        danger
        onClose={() => setQuitting(false)}
        onConfirm={() => void api.quit()}
      >
        {tr(
          'Protection stops too: the PC will not turn off by itself when the UPS battery runs out. To close only the window, use X.',
          'Proteksi ikut berhenti: PC tidak akan dimatikan otomatis saat baterai UPS habis. Kalau hanya ingin menutup jendela, pakai tombol X.',
        )}
      </Confirm>
    </aside>
  )
}

function CountdownBar({ data }: { data: AppData }) {
  const { countdown: c, executing, reading } = data.live
  if (!c && !executing) return null
  const action = actionVerb(c?.action ?? data.policy.action)
  const pct = reading?.battery_pct ?? data.policy.min_battery_pct
  const why = {
    battery: tr(`The battery is at ${pct}%.`, `Baterai tinggal ${pct}%.`),
    runtime: tr('The battery is almost out of time.', 'Sisa waktu baterai hampir habis.'),
    outage: tr('The outage has passed your time limit.', 'Listrik sudah padam melewati batas yang diatur.'),
  }
  return (
    <div role="alert" className="relative shrink-0 bg-bad text-on-fill">
      <div className="flex items-center justify-between gap-6 px-6 py-3.5">
        <div>
          <p className="text-lg font-semibold">
            {c
              ? tr(`The PC will ${action} in ${duration(c.remaining)}`, `PC akan ${action} dalam ${duration(c.remaining)}`)
              : tr(`The PC is about to ${action}`, `Menjalankan ${action}`)}
          </p>
          <p>
            {c
              ? `${why[c.trigger]} ${tr('Save your work now.', 'Simpan pekerjaan sekarang.')}`
              : tr('Waiting for the closing script to finish.', 'Menunggu skrip penutup selesai.')}
          </p>
        </div>
        <button type="button" onClick={() => void api.cancelCountdown()} className="h-10 shrink-0 rounded-md bg-on-fill px-5 font-semibold text-bad">
          {tr('Cancel', 'Batalkan')}
        </button>
      </div>
      {c && <div className="h-1 bg-on-fill/70 transition-[width] duration-1000 ease-linear" style={{ width: `${(c.remaining / c.total) * 100}%` }} />}
    </div>
  )
}

function DemoBar({ data }: { data: AppData }) {
  const { live } = data
  const linked = live.mode !== 'lost'
  const ac = live.outage_secs == null
  const full = (live.reading?.battery_pct ?? 100) > 20
  const act = (l: boolean, a: boolean, b: number | null = null) => void api.demo(l, a, b)
  return (
    <div className="flex shrink-0 items-center gap-2 border-b border-rule bg-sunken px-6 py-2 text-[13px]">
      <p className="mr-auto">
        {tr('Demo mode: the data is not real and the PC will not turn off.', 'Mode simulasi: data tidak nyata, PC tidak akan dimatikan.')}
      </p>
      <Button className="h-8" onClick={() => act(linked, !ac)}>
        {ac ? tr('Cut grid power', 'Padamkan PLN') : tr('Restore grid power', 'Nyalakan PLN')}
      </Button>
      <Button className="h-8" onClick={() => act(linked, ac, full ? 14 : 100)}>
        {full ? tr('Battery 14%', 'Baterai 14%') : tr('Battery 100%', 'Baterai 100%')}
      </Button>
      <Button className="h-8" onClick={() => act(!linked, ac)}>
        {linked ? tr('Unplug USB', 'Cabut USB') : tr('Plug in USB', 'Pasang USB')}
      </Button>
    </div>
  )
}

export function App() {
  const { data, error } = useAppData()
  const [page, setPage] = useState<Page>('overview')
  if (!data) return error ? <p className="p-8 text-bad">VoltDesk could not load its data: {error}</p> : null
  const { language } = data.policy
  setLang(language)
  return (
    <div className="flex h-full flex-col">
      <CountdownBar data={data} />
      {data.meta.demo && <DemoBar data={data} />}
      <div className="flex min-h-0 flex-1">
        <Sidebar page={page} go={setPage} data={data} />
        <main key={`${page} ${language}`} className="min-w-0 flex-1 overflow-y-auto px-6 py-6 [scrollbar-gutter:stable]">
          <div className="mx-auto max-w-[1120px]">
            {page === 'overview' && <Overview data={data} go={setPage} />}
            {page === 'energy' && <Energy data={data} />}
            {page === 'battery' && <Battery data={data} />}
            {page === 'protection' && <Protection data={data} />}
            {page === 'history' && <History data={data} />}
            {page === 'settings' && <Settings data={data} />}
          </div>
        </main>
      </div>
    </div>
  )
}
