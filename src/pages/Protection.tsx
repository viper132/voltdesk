import { useState } from 'react'
import { api } from '../lib/api'
import { check, toDraft, toPolicy, type Draft } from '../lib/form'
import type { AppData } from '../lib/store'
import { Button, field, NumberSetting, Panel, Segmented, Setting, Toggle } from '../ui'

export function Protection({ data }: { data: AppData }) {
  const { live, policy, setPolicy, autostart, setAutostart, meta } = data
  const alarm = live.mode === 'lost' ? null : (live.reading?.alarm_on ?? null)
  const [alarmBusy, setAlarmBusy] = useState(false)
  // Draf hanya ada selama ada perubahan; data langsung dari mesin tidak pernah menimpanya.
  const [draft, setDraft] = useState<Draft | null>(null)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [saved, setSaved] = useState(false)

  const base = toDraft(policy)
  const d = draft ?? base
  const dirty = draft != null && JSON.stringify(draft) !== JSON.stringify(base)
  const errors = check(d)
  const firstError = Object.values(errors)[0]
  const set = <K extends keyof Draft>(key: K, value: Draft[K]) => {
    setDraft({ ...d, [key]: value })
    setError(null)
    setSaved(false)
  }
  const num = (key: 'min_battery_pct' | 'min_runtime_mins' | 'outage_mins' | 'shutdown_grace_secs' | 'kwh_rate_idr' | 'pre_shutdown_timeout_secs' | 'post_restore_delay_secs' | 'selftest_interval_days') => ({
    value: d[key],
    invalid: key in errors,
    onChange: (v: string) => set(key, v),
  })

  const save = async () => {
    setBusy(true)
    try {
      setPolicy(await api.savePolicy(toPolicy(d, policy)))
      setDraft(null)
      setError(null)
      setSaved(true)
    } catch (e) {
      setError(String(e))
    } finally {
      setBusy(false)
    }
  }

  return (
    <div className="space-y-5 pb-20">
      <header>
        <h1 className="text-2xl font-semibold tracking-[-0.02em]">Proteksi</h1>
        <p className="mt-1 text-soft">Mematikan PC dengan aman sebelum baterai UPS habis.</p>
      </header>

      <Panel>
        <Toggle title="Lindungi PC saat listrik padam" checked={d.enabled} onChange={(v) => set('enabled', v)} />
        <Setting
          title="Tindakan"
          hint={
            d.action === 'hibernate'
              ? 'Semua program yang terbuka disimpan dan kembali seperti semula saat PC dinyalakan.'
              : 'Program ditutup dan PC mati. Pekerjaan yang belum disimpan hilang.'
          }
        >
          <Segmented
            label="Tindakan"
            value={d.action}
            options={[
              ['hibernate', 'Hibernate'],
              ['shutdown', 'Shutdown'],
            ]}
            onChange={(v) => set('action', v)}
          />
        </Setting>
      </Panel>

      <Panel title="Bertindak kalau salah satu tercapai">
        <NumberSetting title="Baterai tinggal" unit="%" {...num('min_battery_pct')} />
        <NumberSetting title="Sisa waktu baterai tinggal" unit="menit" {...num('min_runtime_mins')} />
        <NumberSetting title="Listrik sudah padam selama" hint="Isi 0 kalau lama padam tidak perlu jadi patokan." unit="menit" {...num('outage_mins')} />
        <NumberSetting title="Hitung mundur sebelum bertindak" hint="Waktu untuk menyimpan pekerjaan atau membatalkan." unit="detik" {...num('shutdown_grace_secs')} />
        <Toggle title="Buka jendela VoltDesk saat hitung mundur" checked={d.open_on_countdown} onChange={(v) => set('open_on_countdown', v)} />
      </Panel>

      <Panel title="UPS">
        <Toggle
          title="Bunyi alarm UPS"
          hint={
            alarm == null
              ? 'Baru bisa diatur setelah UPS terbaca.'
              : alarm
                ? 'UPS berbunyi saat listrik padam. Langsung berlaku tanpa disimpan.'
                : 'UPS diam saat listrik padam. Peringatan tetap muncul di layar PC.'
          }
          disabled={alarm == null || alarmBusy}
          checked={alarm ?? false}
          onChange={(v) => {
            setAlarmBusy(true)
            api
              .setAlarm(v)
              .then(() => setError(null), (e) => setError(String(e)))
              .finally(() => setAlarmBusy(false))
          }}
        />
      </Panel>

      <Panel title="Aplikasi">
        <Toggle
          title="Menyala bersama Windows"
          hint={meta.demo ? 'Tidak tersedia dalam mode simulasi.' : 'Berjalan diam-diam di tray. Langsung berlaku tanpa disimpan.'}
          disabled={meta.demo}
          checked={autostart}
          onChange={(v) => api.setAutostart(v).then(setAutostart, (e) => setError(String(e)))}
        />
        <Toggle
          title="Tetap menjaga PC setelah jendela ditutup"
          hint={d.close_to_tray ? 'Tombol X menutup jendela, proteksi tetap berjalan di tray.' : 'Tombol X menutup semuanya, termasuk proteksi.'}
          checked={d.close_to_tray}
          onChange={(v) => set('close_to_tray', v)}
        />
      </Panel>

      <Panel title="Baterai dan tarif">
        <NumberSetting title="Tes baterai otomatis setiap" hint="Isi 0 untuk mematikan. Hanya jalan saat PLN normal dan baterai minimal 85%." unit="hari" {...num('selftest_interval_days')} />
        <Setting title="Tanggal pasang baterai" htmlFor="install-date" hint="Ubah setelah mengganti baterai UPS.">
          <input
            id="install-date"
            type="date"
            value={d.battery_install_date}
            onChange={(e) => set('battery_install_date', e.target.value)}
            className={field}
          />
        </Setting>
        <NumberSetting title="Tarif listrik" prefix="Rp" unit="/ kWh" {...num('kwh_rate_idr')} />
      </Panel>

      <Panel title="Skrip (opsional)">
        <div className="space-y-5">
          <div>
            <label htmlFor="pre" className="font-medium">
              Sebelum PC dimatikan
            </label>
            <p className="mt-0.5 text-[13px] text-soft">Misalnya menghentikan container Docker. Lokasi file .bat, .cmd, .ps1, atau .exe.</p>
            <input id="pre" spellCheck={false} value={d.pre_shutdown_script} onChange={(e) => set('pre_shutdown_script', e.target.value)} className={`${field} mt-2 w-full`} />
          </div>
          <NumberSetting title="Tunggu skrip paling lama" unit="detik" {...num('pre_shutdown_timeout_secs')} />
          <div>
            <label htmlFor="post" className="font-medium">
              Setelah listrik menyala lagi
            </label>
            <input id="post" spellCheck={false} value={d.post_restore_script} onChange={(e) => set('post_restore_script', e.target.value)} className={`${field} mt-2 w-full`} />
          </div>
          <NumberSetting title="Jalankan setelah listrik stabil" unit="detik" {...num('post_restore_delay_secs')} />
        </div>
      </Panel>

      {(dirty || error || saved) && (
        <div className="fixed right-6 bottom-5 left-[244px] z-10 flex items-center justify-between gap-4 rounded-lg border border-rule bg-panel py-3 pr-3 pl-5 shadow-lg">
          <p role="status" className={error || (dirty && firstError) ? 'text-bad' : ''}>
            {error ?? (dirty ? (firstError ?? 'Ada perubahan yang belum disimpan.') : 'Tersimpan.')}
          </p>
          <div className="flex gap-2">
            <Button
              onClick={() => {
                setDraft(null)
                setError(null)
                setSaved(false)
              }}
            >
              {dirty ? 'Buang perubahan' : 'Tutup'}
            </Button>
            {dirty && (
              <Button variant="primary" disabled={busy || !!firstError} onClick={save}>
                Simpan
              </Button>
            )}
          </div>
        </div>
      )}
    </div>
  )
}
