import { useMemo, useState } from 'react'
import { useDraft } from '../draft'
import { api } from '../lib/api'
import { withCurrency } from '../lib/form'
import { currencies, currencySymbol } from '../lib/format'
import { tr, type Lang } from '../lib/lang'
import type { AppData } from '../lib/store'
import { applyTheme, savedTheme, type Theme } from '../lib/theme'
import { field, NumberSetting, Panel, Segmented, Setting, Toggle } from '../ui'

export function Settings({ data }: { data: AppData }) {
  const { policy, setPolicy, autostart, setAutostart, meta } = data
  const { d, dirty, set, num, change, bar, setError } = useDraft(data)
  const [theme, setTheme] = useState<Theme>(savedTheme)
  const list = useMemo(currencies, [])
  const fail = (e: unknown) => setError(String(e))

  return (
    <div className="space-y-5 pb-20">
      <h1 className="text-2xl font-semibold tracking-[-0.02em]">{tr('Settings', 'Pengaturan')}</h1>

      <Panel title={tr('Display', 'Tampilan')}>
        <Setting
          title={tr('Language', 'Bahasa')}
          htmlFor="language"
          hint={dirty ? tr('Save or discard your changes first.', 'Simpan atau buang perubahan dulu.') : undefined}
        >
          <select
            id="language"
            value={policy.language}
            disabled={dirty}
            onChange={(e) => api.setLanguage(e.target.value as Lang).then(setPolicy, fail)}
            className={`${field} w-56 disabled:opacity-45`}
          >
            <option value="en">English</option>
            <option value="id">Bahasa Indonesia</option>
          </select>
        </Setting>
        <Setting title={tr('Theme', 'Tema')}>
          <Segmented
            label={tr('Theme', 'Tema')}
            value={theme}
            options={[
              ['system', tr('System', 'Sistem')],
              ['light', tr('Light', 'Terang')],
              ['dark', tr('Dark', 'Gelap')],
            ]}
            onChange={(t) => {
              setTheme(t)
              applyTheme(t)
            }}
          />
        </Setting>
      </Panel>

      <Panel title={tr('Electricity cost', 'Biaya listrik')}>
        <Setting
          title={tr('Currency', 'Mata uang')}
          htmlFor="currency"
          hint={tr(
            'Amounts are not converted by exchange rate. VoltDesk remembers one electricity rate per currency.',
            'Nilainya tidak dikonversi memakai kurs. VoltDesk mengingat satu tarif listrik untuk tiap mata uang.',
          )}
        >
          <select id="currency" value={d.currency} onChange={(e) => change(withCurrency(d, e.target.value, policy))} className={`${field} w-56`}>
            {list.map((c) => (
              <option key={c.code} value={c.code}>
                {c.code} {c.name}
              </option>
            ))}
          </select>
        </Setting>
        <NumberSetting title={tr('Electricity rate', 'Tarif listrik')} prefix={currencySymbol(d.currency)} unit="/ kWh" {...num('kwh_rate')} />
      </Panel>

      <Panel title={tr('App', 'Aplikasi')}>
        <Toggle
          title={tr('Start with Windows', 'Menyala bersama Windows')}
          hint={
            meta.demo
              ? tr('Not available in demo mode.', 'Tidak tersedia dalam mode simulasi.')
              : tr('Runs quietly in the tray. Applies immediately.', 'Berjalan diam-diam di tray. Langsung berlaku tanpa disimpan.')
          }
          disabled={meta.demo}
          checked={autostart}
          onChange={(v) => api.setAutostart(v).then(setAutostart, fail)}
        />
        <Toggle
          title={tr('Keep protecting after the window is closed', 'Tetap menjaga PC setelah jendela ditutup')}
          hint={
            d.close_to_tray
              ? tr('X closes the window. Protection keeps running in the tray.', 'Tombol X menutup jendela, proteksi tetap berjalan di tray.')
              : tr('X closes everything, including protection.', 'Tombol X menutup semuanya, termasuk proteksi.')
          }
          checked={d.close_to_tray}
          onChange={(v) => set('close_to_tray', v)}
        />
      </Panel>
      {bar}
    </div>
  )
}
