export const icons = {
  close: "M3.8 3.8l8.4 8.4M12.2 3.8l-8.4 8.4",
  plus: "M8 2.6v10.8M2.6 8h10.8",
  download: "M8 2.8v7.6M4.8 7.4 8 10.6l3.2-3.2M3.2 13h9.6",
  folder:
    "M2.6 5.1c0-.9.7-1.6 1.6-1.6h2.5l1.5 1.7h3.6c.9 0 1.6.7 1.6 1.6v4.9c0 .9-.7 1.6-1.6 1.6H4.2c-.9 0-1.6-.7-1.6-1.6z",
  check: "M3.6 8.4l2.8 2.8 6-6.4",
  chevron: "M4.2 6.2 8 10l3.8-3.8",
  minimize: "M3.8 8h8.4",
  maximize: "M5.4 3.8h5.2c.9 0 1.6.7 1.6 1.6v5.2c0 .9-.7 1.6-1.6 1.6H5.4c-.9 0-1.6-.7-1.6-1.6V5.4c0-.9.7-1.6 1.6-1.6z",
} as const;

export type IconName = keyof typeof icons;
