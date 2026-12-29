import type { TableColumn } from "#lib/api/index.ts";

/** 0 is "A", 25 is "Z", 26 is "AA", as in every table program. */
export function lettersOf(column: number): string {
  const last = String.fromCharCode(65 + (column % 26));
  return column < 26 ? last : lettersOf(Math.floor(column / 26) - 1) + last;
}

/** Where each column begins, and where the last one ends. A long text never takes all the room. */
export function placesOf(columns: TableColumn[], rem: number, room: number) {
  const most = Math.min(20, Math.max(8, (room / rem) * 0.6));
  let end = 0;
  return [
    0,
    ...columns.map(({ width }) => (end += Math.min(most, Math.max(4, width * 0.52 + 1.25)) * rem)),
  ];
}

/** Nobody walks through more than this. */
const MOST = 100_000;

export function find(rows: string[][], words: string[], first: number) {
  const wanted = words.map((word) => word.toLowerCase());
  const found: { row: number; column: number }[] = [];
  for (let row = first; row < rows.length && found.length < MOST; row++) {
    const line = rows[row]!;
    for (let column = 0; column < line.length; column++) {
      const value = line[column]!.toLowerCase();
      if (wanted.some((word) => value.includes(word))) found.push({ row: row - first, column });
    }
  }
  return found;
}
