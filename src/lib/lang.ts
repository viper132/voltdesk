export type Lang = 'en' | 'id'

let lang: Lang = 'en'

/** Dipanggil App sebelum merender anak-anaknya; halaman dipasang ulang saat bahasa berganti. */
export function setLang(next: Lang) {
  lang = next
  document.documentElement.lang = next
}

export const getLang = () => lang
export const tr = (en: string, id: string) => (lang === 'en' ? en : id)
export const locale = () => tr('en-GB', 'id-ID')
