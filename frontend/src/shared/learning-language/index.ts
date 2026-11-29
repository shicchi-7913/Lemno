import { isTauri } from '@tauri-apps/api/core';
import { load } from '@tauri-apps/plugin-store';
import { useSyncExternalStore } from 'react';

import { isLearningLanguage } from './catalog';

export { languageCodes, languageName } from './catalog';

let settings: Awaited<ReturnType<typeof load>> | undefined;
let snapshot = { language: 'en', languages: ['en'], saving: false };
const listeners = new Set<() => void>();

function publish(language: string, saving: boolean, languages = snapshot.languages) {
  snapshot = { language, languages, saving };
  listeners.forEach((listener) => listener());
}

export async function initLearningLanguage(): Promise<void> {
  let saved: unknown;
  let languages: unknown;
  if (isTauri()) {
    settings = await load('learning-language.json', {
      defaults: { language: 'en' },
      autoSave: false,
    });
    languages = await settings.get('languages');
    saved = await settings.get('language');
  } else {
    const value = localStorage.getItem('lemno.learningLanguage');
    if (value?.startsWith('{')) {
      try {
        ({ language: saved, languages } = JSON.parse(value));
      } catch {
        // Recover the default selection if the local setting is damaged.
      }
    } else {
      saved = value;
    }
  }
  const language = isLearningLanguage(saved) ? saved : 'en';
  const added = Array.isArray(languages) ? languages.filter(isLearningLanguage) : [];
  publish(language, false, [...new Set([...added, language])]);
}

export const getLearningLanguage = () => snapshot.language;

export async function changeLearningLanguage(language: string): Promise<void> {
  if (!isLearningLanguage(language) || snapshot.saving || language === snapshot.language) return;
  const previous = snapshot.language;
  const languages = [...new Set([...snapshot.languages, language])];
  publish(previous, true);
  try {
    if (settings) {
      await settings.set('languages', languages);
      await settings.set('language', language);
      await settings.save();
    } else {
      localStorage.setItem('lemno.learningLanguage', JSON.stringify({ language, languages }));
    }
    publish(language, false, languages);
  } catch (error) {
    publish(previous, false);
    throw error;
  }
}

function subscribe(listener: () => void) {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

export const useLearningLanguage = () => useSyncExternalStore(subscribe, () => snapshot);
