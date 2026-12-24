import { createContext, type ReactNode, useContext, useEffect, useMemo, useState } from 'react';
import { de } from './de.ts';
import { en, type Texts } from './en.ts';
import { createFormats, type Formats } from './formats.ts';

type Language = 'de' | 'en';
type Words = { texts: Texts; formats: Formats; language: Language; choose: (language: Language) => void };

const STORED = 'lighttable.language';
const TEXTS: Record<Language, Texts> = { de, en };
const LOCALES: Record<Language, string> = { de: 'de-DE', en: 'en-GB' };

const LanguageContext = createContext<Words | undefined>(undefined);

/** What the person chose here before, or else the first language of the browser that there is. */
function initialLanguage(): Language {
    const wanted = [localStorage.getItem(STORED), ...navigator.languages];
    for (const name of wanted) {
        const language = name?.slice(0, 2);
        if (language === 'de' || language === 'en') {
            return language;
        }
    }
    return 'en';
}

export function LanguageProvider({ children }: { children: ReactNode }) {
    const [language, setLanguage] = useState(initialLanguage);
    useEffect(() => {
        document.documentElement.lang = language;
    }, [language]);
    const words = useMemo(() => {
        const choose = (chosen: Language) => {
            localStorage.setItem(STORED, chosen);
            setLanguage(chosen);
        };
        return { texts: TEXTS[language], formats: createFormats(LOCALES[language]), language, choose };
    }, [language]);
    return <LanguageContext value={words}>{children}</LanguageContext>;
}

export function useWords(): Words {
    const words = useContext(LanguageContext);
    if (words === undefined) {
        throw new Error('No language was chosen.');
    }
    return words;
}
