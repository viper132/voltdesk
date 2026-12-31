import { duration, int } from './format'
import type { Live, Policy } from './types'

export type Tone = 'ok' | 'warn' | 'bad' | 'idle'

export const toneText: Record<Tone, string> = { ok: 'text-ok', warn: 'text-warn', bad: 'text-bad', idle: 'text-soft' }
export const toneFill: Record<Tone, string> = { ok: 'bg-ok', warn: 'bg-warn', bad: 'bg-bad', idle: 'bg-edge' }

export function headline(live: Live): { tone: Tone; title: string; detail: string } {
  const r = live.reading
  const left = r?.runtime_min == null ? null : `sekitar ${int(r.runtime_min)} menit`
  switch (live.mode) {
    case 'starting':
      return { tone: 'idle', title: 'Mencari UPS', detail: 'Membaca UPS lewat kabel USB.' }
    case 'lost':
      return {
        tone: 'bad',
        title: 'UPS tidak terbaca',
        detail: 'Cek kabel USB dari UPS ke PC. Proteksi baru bekerja lagi setelah UPS terbaca.',
      }
    case 'testing':
      return { tone: 'warn', title: 'Tes baterai berjalan', detail: 'PC memakai baterai sebentar, lalu kembali ke PLN.' }
    case 'battery':
      return {
        tone: 'warn',
        title: 'Listrik PLN padam',
        detail: `Sudah ${duration(live.outage_secs ?? 0)}. ${left ? `Baterai cukup untuk ${left} lagi.` : 'PC memakai baterai UPS.'}`,
      }
    case 'online':
      if (r?.need_replace) return { tone: 'bad', title: 'Baterai UPS perlu diganti', detail: 'Listrik PLN normal, tapi UPS melaporkan baterainya lemah.' }
      if (r?.overload) return { tone: 'bad', title: 'Beban UPS berlebih', detail: 'Lepas sebagian perangkat dari UPS.' }
      return {
        tone: 'ok',
        title: 'Listrik PLN normal',
        detail: left ? `Kalau padam sekarang, PC bertahan ${left}.` : 'UPS siap mengambil alih kalau listrik padam.',
      }
  }
}

export function protection(live: Live, p: Policy): { ok: boolean; title: string; detail: string } {
  if (!p.enabled) return { ok: false, title: 'Proteksi mati', detail: 'PC tidak akan dimatikan otomatis saat baterai habis' }
  if (live.muted.includes('battery'))
    return { ok: false, title: 'Proteksi dibatalkan', detail: 'Aktif lagi setelah listrik menyala. PC bisa mati mendadak kalau baterai habis' }
  const detail = `PC ${actionLabel[p.action]} saat ${rules(p)}`
  if (live.mode === 'lost') return { ok: false, title: 'Proteksi menunggu UPS', detail }
  return { ok: true, title: 'Proteksi aktif', detail }
}

export const actionLabel = { hibernate: 'hibernate', shutdown: 'shutdown' } as const

export function rules(p: Policy): string {
  const parts = [`baterai ${p.min_battery_pct}%`, `sisa waktu ${p.min_runtime_mins} menit`]
  if (p.outage_timeout_secs > 0) parts.push(`padam ${duration(p.outage_timeout_secs)}`)
  return parts.join(', ').replace(/, ([^,]*)$/, ', atau $1')
}

/** Sama dengan `cause_text` di ups.rs, tapi untuk dibaca sendiri di halaman Baterai. */
export function causeText(code: number | null | undefined): string {
  if (code == null) return 'tidak terbaca'
  if (code === 0) return 'belum pernah'
  if (code === 1) return 'tegangan terlalu rendah'
  if (code === 2) return 'tegangan terlalu tinggi'
  if (code === 3) return 'gelombang listrik terganggu'
  if (code === 7) return 'frekuensi di luar batas'
  if ([4, 8, 9].includes(code)) return 'padam atau gangguan sesaat'
  if ([5, 11, 12, 13].includes(code)) return 'tes baterai'
  if (code === 6 || code === 10) return 'perintah mematikan UPS'
  return `kode ${code}`
}

export const eventTitle: Record<string, string> = {
  BLACKOUT: 'Listrik padam',
  GRID_RESTORE: 'Listrik menyala lagi',
  COUNTDOWN: 'Hitung mundur dimulai',
  ABORT: 'Dibatalkan',
  PROTECTION: 'Tindakan proteksi',
  TEST_PASSED: 'Tes baterai lulus',
  TEST_WARNING: 'Tes baterai ada peringatan',
  TEST_FAILED: 'Tes baterai gagal',
  TEST_UNKNOWN: 'Tes baterai tanpa hasil',
  LINK_LOST: 'UPS tidak terbaca',
  LINK_BACK: 'UPS terbaca lagi',
  REPLACE_BATTERY: 'Baterai perlu diganti',
  OVERLOAD: 'Beban berlebih',
  ALARM: 'Bunyi alarm UPS',
  SCRIPT: 'Skrip',
  ENGINE: 'Mesin pemantau',
}
