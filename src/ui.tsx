import { tr } from './lib/lang'
import { useEffect, useId, useRef, type ButtonHTMLAttributes, type ReactNode } from 'react'

type Variant = 'primary' | 'plain' | 'danger'

const variants: Record<Variant, string> = {
  primary: 'bg-ok text-on-fill hover:brightness-110',
  plain: 'border border-rule bg-panel text-ink hover:bg-sunken',
  danger: 'bg-bad text-on-fill hover:brightness-110',
}

export function Button({
  variant = 'plain',
  className = '',
  ...props
}: ButtonHTMLAttributes<HTMLButtonElement> & { variant?: Variant }) {
  return (
    <button
      type="button"
      className={`h-9 shrink-0 rounded-md px-3.5 font-medium whitespace-nowrap disabled:cursor-not-allowed disabled:opacity-45 ${variants[variant]} ${className}`}
      {...props}
    />
  )
}

export function Panel({ title, aside, children, className = '' }: { title?: string; aside?: ReactNode; children: ReactNode; className?: string }) {
  return (
    <section className={`rounded-lg border border-rule bg-panel p-5 ${className}`}>
      {(title || aside) && (
        <header className={`mb-4 flex flex-wrap items-center justify-between gap-x-4 gap-y-2 ${aside ? 'min-h-9' : ''}`}>
          <h2 className="text-[15px] font-semibold whitespace-nowrap">{title}</h2>
          {aside}
        </header>
      )}
      <div>{children}</div>
    </section>
  )
}

export function Rows({ items }: { items: [label: string, value: ReactNode][] }) {
  return (
    <dl className="divide-y divide-rule">
      {items.map(([label, value]) => (
        <div key={label} className="flex items-baseline justify-between gap-6 py-2.5 first:pt-0 last:pb-0">
          <dt className="text-soft">{label}</dt>
          <dd className="text-right font-medium select-text">{value}</dd>
        </div>
      ))}
    </dl>
  )
}

export function Segmented<T extends string | number>({
  label,
  value,
  options,
  onChange,
}: {
  label: string
  value: T
  options: readonly (readonly [T, string])[]
  onChange: (v: T) => void
}) {
  return (
    <div role="group" aria-label={label} className="flex rounded-md bg-sunken p-0.5">
      {options.map(([v, text]) => (
        <button
          key={v}
          type="button"
          aria-pressed={v === value}
          onClick={() => onChange(v)}
          className="h-8 flex-1 rounded-[5px] px-2.5 text-[13px] whitespace-nowrap text-soft hover:text-ink aria-pressed:bg-panel aria-pressed:font-medium aria-pressed:text-ink aria-pressed:shadow-xs"
        >
          {text}
        </button>
      ))}
    </div>
  )
}

export function Setting({ title, hint, children, htmlFor }: { title: string; hint?: ReactNode; children: ReactNode; htmlFor?: string }) {
  return (
    <div className="flex items-center justify-between gap-8 border-t border-rule py-3.5 first:border-0 first:pt-0 last:pb-0">
      <div className="min-w-0">
        <label htmlFor={htmlFor} className="font-medium">
          {title}
        </label>
        {hint && <p className="mt-0.5 max-w-[56ch] text-[13px] text-soft">{hint}</p>}
      </div>
      <div className="shrink-0">{children}</div>
    </div>
  )
}

export function Toggle({ title, hint, checked, disabled, onChange }: { title: string; hint?: ReactNode; checked: boolean; disabled?: boolean; onChange: (v: boolean) => void }) {
  const id = useId()
  return (
    <Setting title={title} hint={hint} htmlFor={id}>
      <button
        id={id}
        type="button"
        role="switch"
        aria-checked={checked}
        disabled={disabled}
        onClick={() => onChange(!checked)}
        className="block h-6 w-11 rounded-full border border-edge bg-sunken p-0.5 transition-colors disabled:opacity-45 aria-checked:border-ok aria-checked:bg-ok"
      >
        <span className={`block size-[18px] rounded-full transition-transform ${checked ? 'translate-x-5 bg-on-fill' : 'bg-edge'}`} />
      </button>
    </Setting>
  )
}

export const field = 'h-9 rounded-md border border-edge bg-panel px-2.5 select-text aria-invalid:border-bad'

export function NumberSetting({
  title,
  hint,
  unit,
  prefix,
  value,
  onChange,
  invalid,
  disabled,
}: {
  title: string
  hint?: ReactNode
  unit: string
  prefix?: string
  value: string
  onChange: (v: string) => void
  invalid?: boolean
  disabled?: boolean
}) {
  const id = useId()
  return (
    <Setting title={title} hint={hint} htmlFor={id}>
      <div className="flex items-center gap-2 text-soft">
        {prefix}
        <input
          id={id}
          inputMode="decimal"
          value={value}
          disabled={disabled}
          aria-invalid={invalid}
          onChange={(e) => onChange(e.target.value)}
          className={`${field} w-24 text-right text-ink disabled:opacity-45`}
        />
        <span className="w-12">{unit}</span>
      </div>
    </Setting>
  )
}

/** Memakai <dialog> bawaan: tombol Esc dan klik di luar selalu menutup. */
export function Confirm({
  open,
  title,
  children,
  confirm,
  danger,
  onConfirm,
  onClose,
}: {
  open: boolean
  title: string
  children: ReactNode
  confirm: string
  danger?: boolean
  onConfirm: () => void
  onClose: () => void
}) {
  const ref = useRef<HTMLDialogElement>(null)
  useEffect(() => {
    const d = ref.current
    if (open && !d?.open) d?.showModal()
    if (!open && d?.open) d.close()
  }, [open])
  return (
    <dialog
      ref={ref}
      onCancel={(e) => {
        e.preventDefault()
        onClose()
      }}
      // Peristiwa ini bisa datang terlambat, saat dialog sudah dibuka lagi.
      onClose={() => !ref.current?.open && onClose()}
      onClick={(e) => e.target === ref.current && onClose()}
      className="m-auto w-[440px] rounded-lg border border-rule bg-panel text-ink shadow-xl"
    >
      <div className="p-5">
        <h2 className="text-base font-semibold">{title}</h2>
        <div className="mt-2 text-soft">{children}</div>
        <div className="mt-6 flex justify-end gap-2">
          <Button onClick={onClose}>{tr('Cancel', 'Batal')}</Button>
          <Button
            variant={danger ? 'danger' : 'primary'}
            onClick={() => {
              onClose()
              onConfirm()
            }}
          >
            {confirm}
          </Button>
        </div>
      </div>
    </dialog>
  )
}

export function Notice({ tone, children, action }: { tone: 'ok' | 'warn' | 'bad'; children: ReactNode; action?: ReactNode }) {
  const color = { ok: 'var(--ok)', warn: 'var(--warn)', bad: 'var(--bad)' }[tone]
  return (
    <div
      role="status"
      className="flex items-center justify-between gap-6 rounded-lg px-4 py-3"
      style={{ background: `color-mix(in oklab, ${color} 14%, var(--panel))` }}
    >
      <p>{children}</p>
      {action}
    </div>
  )
}
