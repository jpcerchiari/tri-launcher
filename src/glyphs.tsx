import type { ReactNode } from "react";

/** Desenhos das opções em cartões e seletores, na cor do texto. */
const glyph = (paths: ReactNode, size = "size-6") => (
  <svg
    viewBox="0 0 24 24"
    className={`${size} shrink-0`}
    fill="none"
    stroke="currentColor"
    strokeWidth="1.6"
    strokeLinecap="round"
    strokeLinejoin="round"
    aria-hidden="true"
  >
    {paths}
  </svg>
);
const soft = { fill: "currentColor", fillOpacity: 0.22 };

const big = "size-11";
export const loaderGlyphs = {
  "": glyph(
    <>
      <path d="M12 2.8 20 7v10l-8 4.2L4 17V7z" />
      <path {...soft} d="M12 2.8 20 7l-8 4.2L4 7z" />
      <path d="M12 11.2v10M4 9.8l2.6 1.4 1.4-.6 2 2 2-.4 2.2.4 1.8-2 1.6.6L20 9.8" />
    </>,
    big,
  ),
  fabric: glyph(
    <>
      <path {...soft} d="M5 5h14v14H5z" />
      <path d="M9.7 5v5M9.7 14.3V19M14.3 5v.4M14.3 9.7v4.6M14.3 18.6v.4M5 9.7h.4M9.7 9.7h4.6M18.6 9.7h.4M5 14.3h4.7M14.3 14.3H19" />
      <path d="M7.4 21v-2M12 21v-2M16.6 21v-2M7.4 5V3M12 5V3M16.6 5V3" />
    </>,
    big,
  ),
  quilt: glyph(
    <>
      <rect x="3.5" y="3.5" width="7.5" height="7.5" rx="1.6" />
      <rect {...soft} x="13" y="3.5" width="7.5" height="7.5" rx="1.6" />
      <rect {...soft} x="3.5" y="13" width="7.5" height="7.5" rx="1.6" />
      <path d="M16.75 12.6 21 16.75 16.75 21l-4.25-4.25z" />
    </>,
    big,
  ),
  neoforge: glyph(
    <>
      <path d="M3 11h4.5V9.5H20c0 3-2 4.7-5 4.9v2.1l2.5 1.7v1.3h-10v-1.3L10 16.5v-2.2C6 14 3.4 13 3 11z" />
      <path
        {...soft}
        d="M13.5 1.8c.3 1.9 2.2 2.3 2.2 4.2a2.2 2.2 0 0 1-4.4 0c0-1 .5-1.5 1-2 .2.7.6.9.8 1 .3-1-.1-2 .4-3.2z"
      />
    </>,
    big,
  ),
  forge: glyph(
    <>
      <path
        {...soft}
        d="M3 8.5h4.5V7H20c0 3.2-2 5-5 5.2v2.6l2.5 2.2v1.5h-10V17l2.5-2.2v-2.6C6 12 3.4 10.5 3 8.5z"
      />
    </>,
    big,
  ),
};

const bars = (filled: number) =>
  glyph(
    <>
      {[4, 10, 16].map((x, index) => (
        <rect
          key={x}
          x={x}
          y={14 - index * 5}
          width="4"
          height={6 + index * 5}
          rx="1"
          {...(index < filled ? { fill: "currentColor" } : { strokeOpacity: 0.45 })}
        />
      ))}
    </>,
  );
export const memoryGlyphs = [bars(1), bars(2), bars(3)] as const;

export const levelGlyphs = {
  quality: glyph(
    <>
      <path {...soft} d="M7 4h10l4 5.5L12 20.5 3 9.5z" />
      <path d="M3 9.5h18M9 9.5l3 11 3-11L12 4z" />
    </>,
    big,
  ),
  balanced: glyph(
    <>
      <path d="M12 3.5v17M8 20.5h8M5 6.5h14" />
      <path {...soft} d="M2 14 5 6.5 8 14a3 3 0 0 1-6 0zM16 14l3-7.5 3 7.5a3 3 0 0 1-6 0z" />
    </>,
    big,
  ),
  fast: glyph(<path {...soft} d="M13.5 2.5 4.5 13.5H11l-1 8 9.5-11.5H13z" />, big),
};

export const windowGlyph = glyph(
  <>
    <rect x="3" y="5" width="18" height="14" rx="2" />
    <path d="M3 9h18M17.5 7h.01M15 7h.01" />
  </>,
);
export const fullscreenGlyph = glyph(
  <path d="M8.5 4H4v4.5M15.5 4H20v4.5M8.5 20H4v-4.5M15.5 20H20v-4.5" />,
);
export const vsyncGlyph = glyph(
  <>
    <rect x="3" y="4.5" width="18" height="12" rx="1.6" />
    <path d="M9 20h6M6.5 10.5h2l1.5-3 2.5 6 1.7-3h3.3" />
  </>,
);
export const tearGlyph = glyph(
  <>
    <path d="M4.6 4.5h14.8A1.6 1.6 0 0 1 21 6.1V9.8H3V6.1a1.6 1.6 0 0 1 1.6-1.6zM5 12.4h18v2.5a1.6 1.6 0 0 1-1.6 1.6H6.6A1.6 1.6 0 0 1 5 14.9z" />
    <path d="M10 20h6" />
  </>,
);

export const builtInGlyph = glyph(
  <>
    <path d="M12 3v9M8.5 8.8 12 12.3l3.5-3.5" />
    <path {...soft} d="M4 13.5h4l1.5 2.5h5l1.5-2.5h4V20H4z" />
  </>,
);
export const wineGlyph = glyph(
  <>
    <path {...soft} d="M7.5 9h9c0 3-1.8 5-4.5 5s-4.5-2-4.5-5z" />
    <path d="M8 3.5h8L16.5 9c0 3-1.8 5-4.5 5s-4.5-2-4.5-5zM12 14v6.5M8.5 20.5h7" />
  </>,
);
export const commandGlyph = glyph(
  <>
    <rect x="3" y="4.5" width="18" height="15" rx="2" />
    <path d="m7 9.5 2.8 2.5L7 14.5M12.5 14.5H17" />
  </>,
);

export const shareGlyphs = {
  group: glyph(
    <>
      <circle {...soft} cx="12" cy="5.8" r="3" />
      <circle cx="5.2" cy="17.6" r="3" />
      <circle cx="18.8" cy="17.6" r="3" />
      <path d="M10.4 8.4 6.8 15M13.6 8.4l3.6 6.6M8.2 17.6h7.6" />
    </>,
  ),
  code: glyph(
    <>
      <rect {...soft} x="2.5" y="7" width="19" height="10" rx="2.2" />
      <path d="M6.5 10v4M9.5 10v4M12 10v4M15 10v4M17.5 10v4" />
    </>,
  ),
  file: glyph(
    <>
      <path {...soft} d="M6 3h8l4.5 4.5V21H6z" />
      <path d="M14 3v4.5h4.5M9.5 13h5.5M9.5 16.5h5.5" />
    </>,
  ),
};
