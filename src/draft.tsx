import { useState } from 'react'
import { api } from './lib/api'
import { check, toDraft, toPolicy, type Draft, type NumberField } from './lib/form'
import { tr } from './lib/lang'
import type { AppData } from './lib/store'
import { Button } from './ui'

/** Perubahan yang belum disimpan. Data langsung dari mesin tidak pernah menimpanya. */
export function useDraft({ policy, setPolicy }: AppData) {
  const [draft, setDraft] = useState<Draft | null>(null)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [saved, setSaved] = useState(false)

  const base = toDraft(policy)
  const d = draft ?? base
  const dirty = draft != null && JSON.stringify(draft) !== JSON.stringify(base)
  const errors = check(d)
  const firstError = Object.values(errors)[0]
  const change = (next: Draft) => {
    setDraft(next)
    setError(null)
    setSaved(false)
  }
  const reset = () => {
    setDraft(null)
    setError(null)
    setSaved(false)
  }
  const save = async () => {
    setBusy(true)
    try {
      setPolicy(await api.savePolicy(toPolicy(d, policy)))
      reset()
      setSaved(true)
    } catch (e) {
      setError(String(e))
    } finally {
      setBusy(false)
    }
  }

  const bar = (dirty || error || saved) && (
    <div className="fixed right-6 bottom-5 left-[244px] z-10 flex items-center justify-between gap-4 rounded-lg border border-rule bg-panel py-3 pr-3 pl-5 shadow-lg">
      <p role="status" className={error || (dirty && firstError) ? 'text-bad' : ''}>
        {error ?? (dirty ? (firstError ?? tr('You have unsaved changes.', 'Ada perubahan yang belum disimpan.')) : tr('Saved.', 'Tersimpan.'))}
      </p>
      <div className="flex gap-2">
        <Button onClick={reset}>{dirty ? tr('Discard changes', 'Buang perubahan') : tr('Close', 'Tutup')}</Button>
        {dirty && (
          <Button variant="primary" disabled={busy || !!firstError} onClick={save}>
            {tr('Save', 'Simpan')}
          </Button>
        )}
      </div>
    </div>
  )

  return {
    d,
    dirty,
    errors,
    bar,
    change,
    setError,
    set: <K extends keyof Draft>(key: K, value: Draft[K]) => change({ ...d, [key]: value }),
    num: (key: NumberField) => ({ value: d[key], invalid: key in errors, onChange: (v: string) => change({ ...d, [key]: v }) }),
  }
}
