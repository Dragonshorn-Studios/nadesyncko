export type Theme = 'dark' | 'light';

const storageKey = 'nadesyncko.theme';

export function loadTheme(): Theme {
  try {
    return localStorage.getItem(storageKey) === 'light' ? 'light' : 'dark';
  } catch {
    return 'dark';
  }
}

export function applyTheme(theme: Theme) {
  document.documentElement.dataset.theme = theme;
}

export function saveTheme(theme: Theme) {
  applyTheme(theme);
  localStorage.setItem(storageKey, theme);
}
