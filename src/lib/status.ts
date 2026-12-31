import { duration, minutes } from './format'
import { tr } from './lang'
import type { Action, Live, Policy } from './types'

export type Tone = 'ok' | 'warn' | 'bad' | 'idle'

export const toneText: Record<Tone, string> = { ok: 'text-ok', warn: 'text-warn', bad: 'text-bad', idle: 'text-soft' }
export const toneFill: Record<Tone, string> = { ok: 'bg-ok', warn: 'bg-warn', bad: 'bg-bad', idle: 'bg-edge' }

export function headline(live: Live): { tone: Tone; title: string; detail: string } {
  const r = live.reading
  const time = r?.runtime_min == null ? null : minutes(Math.round(r.runtime_min))
  switch (live.mode) {
    case 'starting':
      return { tone: 'idle', title: tr('Looking for the UPS', 'Mencari UPS'), detail: tr('Reading the UPS over USB.', 'Membaca UPS lewat kabel USB.') }
    case 'lost':
      return {
        tone: 'bad',
        title: tr('UPS not detected', 'UPS tidak terbaca'),
        detail: tr(
          'Check the USB cable between the UPS and the PC. Protection resumes once the UPS can be read.',
          'Cek kabel USB dari UPS ke PC. Proteksi baru bekerja lagi setelah UPS terbaca.',
        ),
      }
    case 'testing':
      return {
        tone: 'warn',
        title: tr('Battery test running', 'Tes baterai berjalan'),
        detail: tr('The PC runs on battery for a moment, then returns to grid power.', 'PC memakai baterai sebentar, lalu kembali ke PLN.'),
      }
    case 'battery': {
      const out = duration(live.outage_secs ?? 0)
      const left = time
        ? tr(`The battery will last about ${time} more.`, `Baterai cukup untuk sekitar ${time} lagi.`)
        : tr('The PC is running on the UPS battery.', 'PC memakai baterai UPS.')
      return { tone: 'warn', title: tr('Grid power is out', 'Listrik PLN padam'), detail: `${tr(`Out for ${out}.`, `Sudah ${out}.`)} ${left}` }
    }
    case 'online':
      if (r?.need_replace)
        return {
          tone: 'bad',
          title: tr('Replace the UPS battery', 'Baterai UPS perlu diganti'),
          detail: tr('Grid power is normal, but the UPS reports a weak battery.', 'Listrik PLN normal, tapi UPS melaporkan baterainya lemah.'),
        }
      if (r?.overload)
        return { tone: 'bad', title: tr('UPS overloaded', 'Beban UPS berlebih'), detail: tr('Unplug some devices from the UPS.', 'Lepas sebagian perangkat dari UPS.') }
      return {
        tone: 'ok',
        title: tr('Grid power is normal', 'Listrik PLN normal'),
        detail: time
          ? tr(`If the power went out now, the PC would last about ${time}.`, `Kalau padam sekarang, PC bertahan sekitar ${time}.`)
          : tr('The UPS is ready to take over during an outage.', 'UPS siap mengambil alih kalau listrik padam.'),
      }
  }
}

export function protection(live: Live, p: Policy): { ok: boolean; title: string; detail: string } {
  if (!p.enabled)
    return {
      ok: false,
      title: tr('Protection is off', 'Proteksi mati'),
      detail: tr('The PC will not shut down by itself when the battery runs out', 'PC tidak akan dimatikan otomatis saat baterai habis'),
    }
  if (live.muted.includes('battery'))
    return {
      ok: false,
      title: tr('Protection cancelled', 'Proteksi dibatalkan'),
      detail: tr(
        'Active again once power returns. The PC may lose power suddenly when the battery runs out',
        'Aktif lagi setelah listrik menyala. PC bisa mati mendadak kalau baterai habis',
      ),
    }
  const detail = tr(`The PC will ${actionVerb(p.action)} at ${rules(p)}`, `PC ${actionVerb(p.action)} saat ${rules(p)}`)
  if (live.mode === 'lost') return { ok: false, title: tr('Protection is waiting for the UPS', 'Proteksi menunggu UPS'), detail }
  return { ok: true, title: tr('Protection is on', 'Proteksi aktif'), detail }
}

export const actionVerb = (a: Action) => (a === 'hibernate' ? 'hibernate' : tr('shut down', 'shutdown'))

function rules(p: Policy): string {
  const left = minutes(p.min_runtime_mins)
  const parts = [tr(`${p.min_battery_pct}% battery`, `baterai ${p.min_battery_pct}%`), tr(`${left} remaining`, `sisa waktu ${left}`)]
  if (p.outage_timeout_secs > 0) {
    const out = duration(p.outage_timeout_secs)
    parts.push(tr(`${out} without power`, `padam ${out}`))
  }
  const last = parts.pop()
  return parts.length > 1 ? `${parts.join(', ')}, ${tr('or', 'atau')} ${last}` : `${parts[0]} ${tr('or', 'atau')} ${last}`
}

/** Pasangan `cause_text` di ups.rs, untuk halaman Baterai. */
export function causeText(code: number | null | undefined): string {
  if (code == null) return unreadable()
  if (code === 0) return tr('never', 'belum pernah')
  if (code === 1) return tr('low voltage', 'tegangan terlalu rendah')
  if (code === 2) return tr('high voltage', 'tegangan terlalu tinggi')
  if (code === 3) return tr('distorted power', 'gelombang listrik terganggu')
  if (code === 7) return tr('frequency out of range', 'frekuensi di luar batas')
  if ([4, 8, 9].includes(code)) return tr('outage or brief disturbance', 'padam atau gangguan sesaat')
  if ([5, 11, 12, 13].includes(code)) return tr('battery test', 'tes baterai')
  if (code === 6 || code === 10) return tr('UPS shutdown command', 'perintah mematikan UPS')
  return tr(`code ${code}`, `kode ${code}`)
}

export const unreadable = () => tr('not available', 'tidak terbaca')

export function eventTitle(type: string): string {
  switch (type) {
    case 'BLACKOUT': return tr('Power outage', 'Listrik padam')
    case 'GRID_RESTORE': return tr('Power restored', 'Listrik menyala lagi')
    case 'COUNTDOWN': return tr('Countdown started', 'Hitung mundur dimulai')
    case 'ABORT': return tr('Cancelled', 'Dibatalkan')
    case 'PROTECTION': return tr('Protection action', 'Tindakan proteksi')
    case 'TEST_PASSED': return tr('Battery test passed', 'Tes baterai lulus')
    case 'TEST_WARNING': return tr('Battery test warning', 'Tes baterai ada peringatan')
    case 'TEST_FAILED': return tr('Battery test failed', 'Tes baterai gagal')
    case 'TEST_UNKNOWN': return tr('Battery test inconclusive', 'Tes baterai tanpa hasil')
    case 'LINK_LOST': return tr('UPS not detected', 'UPS tidak terbaca')
    case 'LINK_BACK': return tr('UPS detected again', 'UPS terbaca lagi')
    case 'REPLACE_BATTERY': return tr('Replace the battery', 'Baterai perlu diganti')
    case 'OVERLOAD': return tr('Overload', 'Beban berlebih')
    case 'ALARM': return tr('UPS alarm sound', 'Bunyi alarm UPS')
    case 'SCRIPT': return tr('Script', 'Skrip')
    case 'ENGINE': return tr('Monitoring engine', 'Mesin pemantau')
    default: return type
  }
}
