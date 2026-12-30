/** The signs of web/src/lib/files/FileIcon.svelte. */
export const shapes = {
  folder:
    "M5 7.3C5 6.6 5.6 6 6.3 6h3.3c.4 0 .8.2 1 .5l.9 1.2h6.2c.7 0 1.3.6 1.3 1.3v7.7c0 .7-.6 1.3-1.3 1.3H6.3C5.6 18 5 17.4 5 16.7z",
  pdf: "M12 3l2.6 6.4L21 12l-6.4 2.6L12 21l-2.6-6.4L3 12l6.4-2.6zm0 7a2 2 0 100 4 2 2 0 000-4z",
  doc: "M12 3.5l8.5 8.5-8.5 8.5L3.5 12zm0 5.5l-3 3 3 3 3-3z",
  text: "M5 5h14v2.6H5zm0 5.7h14v2.6H5zm0 5.7h9V19H5z",
  sheet: "M5 5h6.2v6.2H5zm7.8 0H19v6.2h-6.2zM5 12.8h6.2V19H5zm7.8 0H19V19h-6.2z",
  picture:
    "M12 4a3.6 3.6 0 013.5 4.5A3.6 3.6 0 1115.5 15.5 3.6 3.6 0 118.5 15.5 3.6 3.6 0 118.5 8.5 3.6 3.6 0 0112 4zm0 5.8a2.2 2.2 0 100 4.4 2.2 2.2 0 000-4.4z",
};
export type Kind = Exclude<keyof typeof shapes, "folder">;

export interface Book {
  name: string;
  kind: Kind;
  /** What is written inside. All of it is made up. */
  text: string;
}

export const books: Book[] = [
  { name: "Kitchen quote.pdf", kind: "pdf", text: "A wider kitchen window on the ground floor, painted olive green" },
  { name: "Budget 2027.xlsx", kind: "sheet", text: "Kitchen window, March, 3200. Electrician, March, 2040. Garden, May, 450" },
  { name: "School letter.docx", kind: "doc", text: "Ida will be away on Friday, as we are going to the lake" },
  { name: "Receipt.jpg", kind: "picture", text: "Glass, receipt 0932, kitchen window 820.00, delivery 35.00, paid by card" },
  { name: "Bread recipe.pdf", kind: "pdf", text: "500 g flour, 350 g water, a little olive oil. Bake for 45 minutes" },
  { name: "Shopping.md", kind: "text", text: "Flour, olive oil, salt, rosemary" },
  { name: "Boarding pass.pdf", kind: "pdf", text: "Lisbon, gate 14, seat 22A, boarding at 9:40" },
  { name: "Lighting quote.docx", kind: "doc", text: "Three new lights above the kitchen window, six sockets" },
  { name: "Whiteboard.jpg", kind: "picture", text: "Lake weekend: who drives, who cooks, who brings the tent" },
  { name: "Rental contract.pdf", kind: "pdf", text: "The rent is due on the first day of every month" },
  { name: "Timetable.xlsx", kind: "sheet", text: "Monday maths, Tuesday music, Friday swimming" },
];

export interface Hit {
  book: Book;
  before: string;
  word: string;
  after: string;
}

const escaped = (word: string) => word.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");

/** Like the search of Raff: every word counts, and the beginning of one is enough. */
export function find(query: string): Hit[] {
  const words = query.trim().split(/\s+/).filter(Boolean);
  if (!words.length) return [];
  const starts = words.map((word) => new RegExp(`(?<!\\p{L})${escaped(word)}`, "iu"));
  const phrase = new RegExp(`(?<!\\p{L})${words.map(escaped).join("\\s+")}`, "iu");
  return books
    .filter((book) => starts.every((start) => start.test(`${book.name} ${book.text}`)))
    .map((book) => {
      const hit = phrase.exec(book.text) ?? starts.map((start) => start.exec(book.text)).find(Boolean);
      if (!hit) return { book, before: book.text, word: "", after: "" };
      const end = hit.index + hit[0].length;
      return { book, before: book.text.slice(0, hit.index), word: hit[0], after: book.text.slice(end) };
    });
}
