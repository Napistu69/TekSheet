// Small line icons (drawn with SVG so they stay sharp at any scaling).
const P: Record<string, string> = {
  file: "M6 3h8l4 4v14H6zM14 3v4h4",
  open: "M3 7h6l2 2h10v10H3z",
  save: "M5 3h11l3 3v15H5zM8 3v6h8V3M8 21v-7h8v7",
  undo: "M9 7L4 12l5 5M4 12h11a5 5 0 010 10h-2",
  redo: "M15 7l5 5-5 5M20 12H9a5 5 0 000 10h2",
  bold: "M7 4h6a4 4 0 010 8H7zM7 12h7a4 4 0 010 8H7z",
  italic: "M10 4h8M6 20h8M14 4l-4 16",
  underline: "M7 4v7a5 5 0 0010 0V4M5 21h14",
  strike: "M5 12h14M16 6a4 3 0 00-4-2c-3 0-4 2-4 3M8 18a4 3 0 004 2c3 0 4-2 4-3",
  left: "M4 6h16M4 10h10M4 14h16M4 18h10",
  center: "M4 6h16M7 10h10M4 14h16M7 18h10",
  right: "M4 6h16M10 10h10M4 14h16M10 18h10",
  wrap: "M4 6h16M4 12h13a3 3 0 010 6h-4M15 16l-2 2 2 2M4 18h6",
  fill: "M5 13l7-7 7 7-7 7zM19 15c1 2 2 3 2 4a2 2 0 01-4 0c0-1 1-2 2-4",
  text: "M6 18l6-14 6 14M8.5 12h7",
  border: "M4 4h16v16H4zM4 12h16M12 4v16",
  merge: "M4 6h16v12H4zM8 12h8M10 10l-2 2 2 2M14 10l2 2-2 2",
  freeze: "M4 4h16v16H4zM4 9h16M9 4v16",
  sortAsc: "M7 4v16M3 16l4 4 4-4M14 6h7M14 11h5M14 16h3",
  sortDesc: "M7 4v16M3 8l4-4 4 4M14 6h3M14 11h5M14 16h7",
  filter: "M4 5h16l-6 8v6l-4 2v-8z",
  check: "M5 12l4 4 10-10",
  cf: "M4 4h7v7H4zM13 4h7v7h-7zM4 13h7v7H4zM13 13h7v7h-7z",
  search: "M11 4a7 7 0 110 14 7 7 0 010-14zM20 20l-4-4",
  history: "M4 12a8 8 0 108-8 8 8 0 00-7 4M4 4v4h4M12 8v4l3 2",
  gear: "M12 9a3 3 0 110 6 3 3 0 010-6zM19 12l2-1-1-3-2 .2-1.2-1.2L17 5l-3-1-1 2h-2l-1-2-3 1 .2 2L6 8.2 4 8l-1 3 2 1v1l-2 1 1 3 2-.2 1.2 1.2L7 19l3 1 1-2h2l1 2 3-1-.2-2 1.2-1.2 2 .2 1-3-2-1z",
  info: "M12 3a9 9 0 110 18 9 9 0 010-18zM12 10v7M12 7v.5",
  plus: "M12 5v14M5 12h14",
  close: "M6 6l12 12M18 6L6 18",
  palette: "M4 6h16M4 12h16M4 18h10",
  percent: "M6 18L18 6M7 6a1.5 1.5 0 110 3 1.5 1.5 0 010-3zM17 15a1.5 1.5 0 110 3 1.5 1.5 0 010-3z",
  money: "M12 3v18M16 7c-1-1-2.5-1.5-4-1.5-2 0-3.5 1-3.5 2.7 0 4 7.5 2 7.5 6 0 1.7-1.7 2.8-4 2.8-1.7 0-3.2-.6-4.2-1.6",
  recent: "M12 3a9 9 0 110 18 9 9 0 010-18zM12 7v5l3 2",
  chevron: "M9 6l6 6-6 6",
  down: "M6 9l6 6 6-6",
  warn: "M12 3l10 18H2zM12 10v5M12 18v.5",
};
export function Icon({ name, title }: { name: keyof typeof P | string; title?: string }) {
  return (
    <svg className="icon" viewBox="0 0 24 24" aria-hidden={title ? undefined : true} role={title ? "img" : undefined}>
      {title ? <title>{title}</title> : null}
      <path d={P[name] ?? P.file} />
    </svg>
  );
}
