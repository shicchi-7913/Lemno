import { useEffect, useMemo, useRef, useState } from 'react';

import { useI18n } from '@/shared/i18n';
import {
  changeLearningLanguage,
  languageCodes,
  languageName,
  useLearningLanguage,
} from '@/shared/learning-language';
import { ButtonBase } from '@/shared/ui/ButtonBase';
import { Icon } from '@/shared/ui/Icon';
import { Input } from '@/shared/ui/Input';
import { useToast } from '@/shared/ui/Toast';

import styles from './sidebar.module.scss';

export const LanguageSwitcher = () => {
  const { t, locale } = useI18n();
  const { language, languages, saving } = useLearningLanguage();
  const [adding, setAdding] = useState(false);
  const [query, setQuery] = useState('');
  const [limit, setLimit] = useState(50);
  const searchRef = useRef<HTMLInputElement>(null);
  const candidates = useMemo(() => {
    if (!adding) return [];
    const collator = new Intl.Collator(locale);
    return languageCodes
      .filter((code) => !languages.includes(code))
      .map((code) => ({
        code,
        name: languageName(code, locale),
        english: languageName(code, 'en'),
      }))
      .sort((a, b) => collator.compare(a.name, b.name));
  }, [adding, languages, locale]);
  const search = query.trim().toLocaleLowerCase(locale);
  const matches = candidates.filter(({ code, name, english }) =>
    [code, name, english].some((value) => value.toLocaleLowerCase(locale).includes(search)),
  );
  const visible = adding ? matches.slice(0, limit).map((item) => item.code) : languages;
  const detailsRef = useRef<HTMLDetailsElement>(null);
  const summaryRef = useRef<HTMLElement>(null);
  const [open, setOpen] = useState(false);
  const notify = useToast();

  useEffect(() => {
    if (adding) searchRef.current?.focus();
  }, [adding]);

  useEffect(() => {
    if (!open) return;
    function dismiss(event: Event) {
      if (event.target instanceof Node && !detailsRef.current?.contains(event.target)) {
        detailsRef.current!.open = false;
      }
    }
    function escape(event: KeyboardEvent) {
      if (event.key === 'Escape') {
        detailsRef.current!.open = false;
        summaryRef.current?.focus();
      }
    }
    document.addEventListener('pointerdown', dismiss);
    document.addEventListener('focusin', dismiss);
    document.addEventListener('keydown', escape);
    return () => {
      document.removeEventListener('pointerdown', dismiss);
      document.removeEventListener('focusin', dismiss);
      document.removeEventListener('keydown', escape);
    };
  }, [open]);

  return (
    <details
      ref={detailsRef}
      className={styles.profileSwitcher}
      onToggle={(event) => {
        setOpen(event.currentTarget.open);
        if (!event.currentTarget.open) {
          setAdding(false);
          setQuery('');
          setLimit(50);
        }
      }}
    >
      <summary ref={summaryRef} className={styles.profileCard} aria-label={t('learningLanguage')}>
        <Icon name="globe" size={18} />
        <strong>{t('learnLanguage', { language: languageName(language, locale) })}</strong>
        <span className={styles.profileChevron}>
          <Icon name="down" size={13} />
        </span>
      </summary>
      <div className={styles.profileMenu}>
        {adding && (
          <Input
            ref={searchRef}
            type="search"
            value={query}
            placeholder={t('searchLanguages')}
            aria-label={t('searchLanguages')}
            onChange={(event) => {
              setQuery(event.target.value);
              setLimit(50);
            }}
          />
        )}
        <div className={styles.profileList} role="group" aria-label={t('learningLanguage')}>
          {visible.map((code) => (
            <ButtonBase
              key={code}
              type="button"
              className={styles.profileOption}
              aria-pressed={code === language}
              disabled={saving}
              onClick={async () => {
                try {
                  await changeLearningLanguage(code);
                  detailsRef.current!.open = false;
                  summaryRef.current?.focus();
                } catch {
                  notify(t('learningLanguageError'));
                }
              }}
            >
              <span>{languageName(code, locale)}</span>
              {code === language && <Icon name="check" size={14} />}
            </ButtonBase>
          ))}
          {adding && !matches.length && <p role="status">{t('noMatchingLanguages')}</p>}
          {adding && matches.length > limit && (
            <ButtonBase className={styles.profileOption} onClick={() => setLimit(limit + 50)}>
              {t('showMoreLanguages')}
            </ButtonBase>
          )}
        </div>
        {!adding && (
          <ButtonBase className={styles.profileOption} onClick={() => setAdding(true)}>
            <Icon name="plus" size={14} />
            {t('addLanguage')}
          </ButtonBase>
        )}
      </div>
    </details>
  );
};
