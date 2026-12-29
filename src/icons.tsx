import type { ReactNode } from "react";

const icon = (paths: ReactNode) => (
  <svg
    viewBox="0 0 16 16"
    className="size-5 shrink-0"
    fill="none"
    stroke="currentColor"
    strokeWidth="1.5"
    strokeLinecap="round"
    strokeLinejoin="round"
    aria-hidden="true"
  >
    {paths}
  </svg>
);

export const instancesIcon = icon(
  <>
    <rect x="2" y="2" width="5" height="5" rx="1.2" />
    <rect x="9" y="2" width="5" height="5" rx="1.2" />
    <rect x="2" y="9" width="5" height="5" rx="1.2" />
    <rect x="9" y="9" width="5" height="5" rx="1.2" />
  </>,
);
export const modsIcon = icon(
  <>
    <path d="M8 1.8 13.5 5v6L8 14.2 2.5 11V5z" />
    <path d="M2.5 5 8 8.2 13.5 5M8 8.2v6" />
  </>,
);
export const galleryIcon = icon(
  <>
    <rect x="1.8" y="3" width="12.4" height="10" rx="1.6" />
    <circle cx="5.4" cy="6.4" r="1.1" />
    <path d="m2.4 11.6 3.4-2.8 2.4 1.8 2.6-2.8 3 2.8" />
  </>,
);
export const configIcon = icon(
  <>
    <path d="M2 5h6M12 5h2M2 11h2M8 11h6" />
    <circle cx="10" cy="5" r="1.8" />
    <circle cx="6" cy="11" r="1.8" />
  </>,
);
export const bedrockIcon = icon(
  <>
    <rect x="2" y="2" width="12" height="12" rx="2" />
    <path d="M2 6h5v4H2M7 6h7M10 10v4" />
  </>,
);
/** O traço fica mais grosso para o botão ser lido mesmo apagado. */
export const powerIcon = (
  <svg
    viewBox="0 0 24 24"
    fill="none"
    stroke="currentColor"
    strokeWidth="2.6"
    strokeLinecap="round"
    aria-hidden="true"
    className="size-4.5"
  >
    <path d="M12 3v8.5M6.6 6.6a7.6 7.6 0 1 0 10.8 0" />
  </svg>
);

export const lockIcon = icon(
  <>
    <rect x="3" y="7" width="10" height="7" rx="1.4" />
    <path d="M5.2 7V5a2.8 2.8 0 0 1 5.6 0v2" />
  </>,
);
export const friendsIcon = icon(
  <>
    <rect x="3" y="2" width="5" height="5" rx="1" />
    <path d="M1.8 14v-3.2A1.3 1.3 0 0 1 3.1 9.5h4.8a1.3 1.3 0 0 1 1.3 1.3V14M10.5 3h2.6v3.4h-2.6M11.6 9.5h1.3a1.3 1.3 0 0 1 1.3 1.3V14" />
  </>,
);
export const preferencesIcon = icon(
  <>
    <circle cx="8" cy="8" r="2.2" />
    <path d="M8 1.8v2M8 12.2v2M1.8 8h2M12.2 8h2M3.6 3.6 5 5M11 11l1.4 1.4M12.4 3.6 11 5M5 11l-1.4 1.4" />
  </>,
);
export const minimizeIcon = icon(<path d="M4 8h8" />);
export const maximizeIcon = icon(<rect x="4" y="4" width="8" height="8" rx="1" />);
export const closeIcon = icon(<path d="m4.5 4.5 7 7M11.5 4.5l-7 7" />);

/** As três faces de um bloco: a marca do Tri Launcher. */
export const logo = (
  <svg
    viewBox="0 0 32 32"
    className="size-6 shrink-0 fill-accent transition-[fill]"
    aria-hidden="true"
  >
    <path d="M16 3 27 9 16 15 5 9z" />
    <path d="M4 11.2 15 17.2V29L4 23z" opacity="0.55" />
    <path d="M28 11.2 17 17.2V29l11-6z" opacity="0.8" />
  </svg>
);
