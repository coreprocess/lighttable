import { tokens } from '@fluentui/react-components';

export function Logo() {
    const brand = tokens.colorBrandForeground1;
    return (
        <svg aria-hidden="true" width="28" height="28" viewBox="0 0 28 28" fill="none">
            <rect x="1" y="5" width="26" height="18" rx="3" fill={brand} />
            <rect x="4" y="8" width="20" height="12" rx="1" fill={tokens.colorNeutralBackground1} />
            <circle cx="16.5" cy="13.5" r="3.5" stroke={brand} strokeWidth="1.6" />
            <path d="M19 16l3 3" stroke={brand} strokeWidth="1.8" strokeLinecap="round" />
        </svg>
    );
}
