import { useMemo, useState } from 'react'
import { api } from '../lib/api'
import { clock, longDay } from '../lib/format'
import { tr } from '../lib/lang'
import { dayKey } from '../lib/stats'
import { eventTitle, toneFill, type Tone } from '../lib/status'
import type { AppData } from '../lib/store'
import type { PowerEvent } from '../lib/types'
import { Button, Confirm, field, Notice, Segmented } from '../ui'

const tone: Record<PowerEvent['severity'], Tone> = { INFO: 'ok', WARNING: 'warn', CRITICAL: 'bad' }
type Filter = 'all' | PowerEvent['severity']

export function History({ data }: { data: AppData }) {
  const [filter, setFilter] = useState<Filter>('all')
  const [query, setQuery] = useState('')
  const [asking, setAsking] = useState(false)
  const [note, setNote] = useState<{ tone: 'ok' | 'bad'; text: string } | null>(null)

  const groups = useMemo(() => {
    const q = query.trim().toLowerCase()
    const out = new Map<string, PowerEvent[]>()
    for (const e of data.events) {
      if (filter !== 'all' && e.severity !== filter) continue
      const date = new Date(e.timestamp * 1000)
      if (q && !`${eventTitle(e.event_type)} ${e.message} ${longDay(date)}`.toLowerCase().includes(q)) continue
      const key = dayKey(date)
      out.set(key, [...(out.get(key) ?? []), e])
    }
    return [...out]
  }, [data.events, filter, query])

  const fail = (e: unknown) => setNote({ tone: 'bad', text: String(e) })

  return (
    <div className="space-y-5">
      <header className="flex items-center justify-between gap-4">
        <h1 className="text-2xl font-semibold tracking-[-0.02em]">{tr('History', 'Riwayat')}</h1>
        <div className="flex gap-2">
          <Button
            disabled={!data.events.length}
            onClick={() => api.exportEvents().then((path) => setNote({ tone: 'ok', text: tr(`Saved to ${path}`, `Tersimpan di ${path}`) }), fail)}
          >
            {tr('Save as CSV', 'Simpan ke CSV')}
          </Button>
          <Button disabled={!data.events.length} onClick={() => setAsking(true)}>
            {tr('Delete all', 'Hapus semua')}
          </Button>
        </div>
      </header>

      {note && (
        <Notice tone={note.tone} action={<Button onClick={() => setNote(null)}>{tr('Close', 'Tutup')}</Button>}>
          <span className="break-all select-text">{note.text}</span>
        </Notice>
      )}

      <div className="flex items-center justify-between gap-4">
        <Segmented
          label={tr('Level', 'Tingkat')}
          value={filter}
          options={[
            ['all', tr('All', 'Semua')],
            ['INFO', 'Info'],
            ['WARNING', tr('Warning', 'Peringatan')],
            ['CRITICAL', tr('Critical', 'Penting')],
          ]}
          onChange={setFilter}
        />
        <input type="search" aria-label={tr('Search history', 'Cari riwayat')} placeholder={tr('Search', 'Cari')} value={query} onChange={(e) => setQuery(e.target.value)} className={`${field} w-64`} />
      </div>

      {groups.length === 0 ? (
        <p className="rounded-lg border border-rule bg-panel p-5 text-soft">
          {data.events.length
            ? tr('No matching entries.', 'Tidak ada catatan yang cocok.')
            : tr(
                'Nothing has happened yet. Outages, battery tests, and UPS problems will be recorded here.',
                'Belum ada kejadian. Listrik padam, tes baterai, dan gangguan UPS akan tercatat di sini.',
              )}
        </p>
      ) : (
        groups.map(([key, items]) => (
          <section key={key}>
            <h2 className="mb-2 font-medium text-soft">{longDay(new Date(items[0]!.timestamp * 1000))}</h2>
            <ul className="divide-y divide-rule rounded-lg border border-rule bg-panel">
              {items.map((e) => (
                <li key={e.id} className="grid grid-cols-[72px_10px_220px_1fr] items-baseline gap-3 px-5 py-3">
                  <time className="text-soft">{clock(e.timestamp * 1000, true)}</time>
                  <span className={`size-2 rounded-full ${toneFill[tone[e.severity] ?? 'idle']}`} />
                  <span className="font-medium">{eventTitle(e.event_type)}</span>
                  <span className="text-soft select-text">{e.message}</span>
                </li>
              ))}
            </ul>
          </section>
        ))
      )}

      <Confirm
        open={asking}
        title={tr('Delete all history?', 'Hapus semua riwayat?')}
        confirm={tr('Delete', 'Hapus')}
        danger
        onClose={() => setAsking(false)}
        onConfirm={() => api.clearEvents().then(data.reloadEvents, fail)}
      >
        {tr(
          `Entries to delete: ${data.events.length}. This cannot be undone. Energy data is kept.`,
          `${data.events.length} catatan akan dihapus dan tidak bisa dikembalikan. Data energi tidak ikut terhapus.`,
        )}
      </Confirm>
    </div>
  )
}
