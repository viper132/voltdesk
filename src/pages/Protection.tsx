import { useState } from 'react'
import { useDraft } from '../draft'
import { api } from '../lib/api'
import { tr } from '../lib/lang'
import type { AppData } from '../lib/store'
import { field, NumberSetting, Panel, Segmented, Setting, Toggle } from '../ui'

export function Protection({ data }: { data: AppData }) {
  const { live } = data
  const { d, set, num, bar, setError } = useDraft(data)
  const alarm = live.mode === 'lost' ? null : (live.reading?.alarm_on ?? null)
  const [alarmBusy, setAlarmBusy] = useState(false)
  const unit = { min: tr('min', 'menit'), sec: tr('sec', 'detik'), day: tr('days', 'hari') }

  return (
    <div className="space-y-5 pb-20">
      <header>
        <h1 className="text-2xl font-semibold tracking-[-0.02em]">{tr('Protection', 'Proteksi')}</h1>
        <p className="mt-1 text-soft">{tr('Turns the PC off safely before the UPS battery runs out.', 'Mematikan PC dengan aman sebelum baterai UPS habis.')}</p>
      </header>

      <Panel>
        <Toggle title={tr('Protect the PC during outages', 'Lindungi PC saat listrik padam')} checked={d.enabled} onChange={(v) => set('enabled', v)} />
        <Setting
          title={tr('Action', 'Tindakan')}
          hint={
            d.action === 'hibernate'
              ? tr(
                  'Open programs are saved and come back as they were when the PC is turned on.',
                  'Semua program yang terbuka disimpan dan kembali seperti semula saat PC dinyalakan.',
                )
              : tr('Programs are closed and the PC turns off. Unsaved work is lost.', 'Program ditutup dan PC mati. Pekerjaan yang belum disimpan hilang.')
          }
        >
          <Segmented
            label={tr('Action', 'Tindakan')}
            value={d.action}
            options={[
              ['hibernate', 'Hibernate'],
              ['shutdown', tr('Shut down', 'Shutdown')],
            ]}
            onChange={(v) => set('action', v)}
          />
        </Setting>
      </Panel>

      <Panel title={tr('Act when any of these is reached', 'Bertindak kalau salah satu tercapai')}>
        <NumberSetting title={tr('Battery down to', 'Baterai tinggal')} unit="%" {...num('min_battery_pct')} />
        <NumberSetting title={tr('Battery time left', 'Sisa waktu baterai tinggal')} unit={unit.min} {...num('min_runtime_mins')} />
        <NumberSetting
          title={tr('Power has been out for', 'Listrik sudah padam selama')}
          hint={tr('Enter 0 to ignore how long the outage lasts.', 'Isi 0 kalau lama padam tidak perlu jadi patokan.')}
          unit={unit.min}
          {...num('outage_mins')}
        />
        <NumberSetting
          title={tr('Countdown before acting', 'Hitung mundur sebelum bertindak')}
          hint={tr('Time to save your work or cancel.', 'Waktu untuk menyimpan pekerjaan atau membatalkan.')}
          unit={unit.sec}
          {...num('shutdown_grace_secs')}
        />
        <Toggle
          title={tr('Open the VoltDesk window during the countdown', 'Buka jendela VoltDesk saat hitung mundur')}
          checked={d.open_on_countdown}
          onChange={(v) => set('open_on_countdown', v)}
        />
      </Panel>

      <Panel title="UPS">
        <Toggle
          title={tr('UPS alarm sound', 'Bunyi alarm UPS')}
          hint={
            alarm == null
              ? tr('Available once the UPS can be read.', 'Baru bisa diatur setelah UPS terbaca.')
              : alarm
                ? tr('The UPS beeps during an outage. Applies immediately.', 'UPS berbunyi saat listrik padam. Langsung berlaku tanpa disimpan.')
                : tr('The UPS stays silent during an outage. Warnings still appear on the PC.', 'UPS diam saat listrik padam. Peringatan tetap muncul di layar PC.')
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
        <NumberSetting
          title={tr('Test the battery automatically every', 'Tes baterai otomatis setiap')}
          hint={tr(
            'Enter 0 to turn off. Runs only when grid power is normal and the battery is at least 85%.',
            'Isi 0 untuk mematikan. Hanya jalan saat PLN normal dan baterai minimal 85%.',
          )}
          unit={unit.day}
          {...num('selftest_interval_days')}
        />
        <Setting
          title={tr('Battery installed on', 'Tanggal pasang baterai')}
          htmlFor="install-date"
          hint={tr('Change this after replacing the UPS battery.', 'Ubah setelah mengganti baterai UPS.')}
        >
          <input id="install-date" type="date" value={d.battery_install_date} onChange={(e) => set('battery_install_date', e.target.value)} className={field} />
        </Setting>
      </Panel>

      <Panel title={tr('Scripts (optional)', 'Skrip (opsional)')}>
        <div className="space-y-5">
          <div>
            <label htmlFor="pre" className="font-medium">
              {tr('Before the PC turns off', 'Sebelum PC dimatikan')}
            </label>
            <p className="mt-0.5 text-[13px] text-soft">
              {tr(
                'For example, to stop Docker containers. Path to a .bat, .cmd, .ps1, or .exe file.',
                'Misalnya menghentikan container Docker. Lokasi file .bat, .cmd, .ps1, atau .exe.',
              )}
            </p>
            <input id="pre" spellCheck={false} value={d.pre_shutdown_script} onChange={(e) => set('pre_shutdown_script', e.target.value)} className={`${field} mt-2 w-full`} />
          </div>
          <NumberSetting title={tr('Wait for the script at most', 'Tunggu skrip paling lama')} unit={unit.sec} {...num('pre_shutdown_timeout_secs')} />
          <div>
            <label htmlFor="post" className="font-medium">
              {tr('After power returns', 'Setelah listrik menyala lagi')}
            </label>
            <input id="post" spellCheck={false} value={d.post_restore_script} onChange={(e) => set('post_restore_script', e.target.value)} className={`${field} mt-2 w-full`} />
          </div>
          <NumberSetting title={tr('Run once power has been stable for', 'Jalankan setelah listrik stabil')} unit={unit.sec} {...num('post_restore_delay_secs')} />
        </div>
      </Panel>
      {bar}
    </div>
  )
}
