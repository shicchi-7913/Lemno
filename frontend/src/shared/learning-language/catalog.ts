// Active individual languages and macrolanguages from the IANA Language Subtag Registry (2026-11-18).
import registry from './language-names.json';

const names: Record<string, string> = registry;
const displayNames = new Map<string, Intl.DisplayNames>();

export const languageCodes = Object.keys(names);
export const isLearningLanguage = (value: unknown): value is string =>
  typeof value === 'string' && Object.prototype.hasOwnProperty.call(names, value);

export function languageName(code: string, locale: string) {
  let formatter = displayNames.get(locale);
  if (!formatter) {
    formatter = new Intl.DisplayNames(locale, { type: 'language', fallback: 'none' });
    displayNames.set(locale, formatter);
  }
  return formatter.of(code) ?? names[code];
}
