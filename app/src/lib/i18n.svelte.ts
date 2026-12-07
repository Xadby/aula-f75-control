export type Locale = 'pt-BR' | 'ru';

const STORAGE_KEY = 'openf75.ui-language';

export const language = $state<{ locale: Locale }>({ locale: 'pt-BR' });

export function loadLanguage() {
  try {
    const stored = localStorage.getItem(STORAGE_KEY);
    if (stored === 'ru' || stored === 'pt-BR') language.locale = stored;
  } catch {
    // Storage can be unavailable; use the default for this session.
  }
}

export function setLanguage(locale: Locale) {
  language.locale = locale;
  try {
    localStorage.setItem(STORAGE_KEY, locale);
  } catch {
    // Storage can be unavailable; the choice then lasts for this session only.
  }
}

export function tr(portuguese: string, russian: string): string {
  return language.locale === 'ru' ? russian : portuguese;
}
