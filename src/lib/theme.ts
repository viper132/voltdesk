export type Theme = 'system' | 'light' | 'dark'

const KEY = 'voltdesk-theme'
const dark = matchMedia('(prefers-color-scheme: dark)')

export function savedTheme(): Theme {
  const v = localStorage.getItem(KEY)
  return v === 'light' || v === 'dark' ? v : 'system'
}

export function applyTheme(theme: Theme) {
  localStorage.setItem(KEY, theme)
  const resolved = theme === 'system' ? (dark.matches ? 'dark' : 'light') : theme
  document.documentElement.dataset.theme = resolved
}

dark.addEventListener('change', () => applyTheme(savedTheme()))
