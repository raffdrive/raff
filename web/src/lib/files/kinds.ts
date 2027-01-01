import type { FileKind } from "#lib/api/index.ts";
import type { Source } from "./actions.ts";

/** Decides the icon of a file and how it opens. */
export type Kind = FileKind | "other";

/** What there is to know about that: its name, and what the server saw in it. */
export interface Named {
  name: string;
  fileKind?: FileKind | null;
}

const endings: Record<Exclude<Kind, "other">, string> = {
  pdf: "pdf",
  doc: "doc docx docm odt rtf pages ppt pptx pptm odp key epub",
  sheet: "xls xlsx xlsm xlsb ods csv tsv numbers",
  picture: "jpg jpeg png gif webp avif svg bmp ico heic heif tif tiff raw dng cr2 nef arw psd",
  video: "mp4 m4v mov webm mkv avi divx wmv mpg mpeg vob m2ts mts 3gp 3g2 flv f4v mxf ogv",
  sound: "mp3 m4a aac wav flac ogg opus oga wma mka ac3 dts amr aif aiff caf ape wv",
  text: "txt md markdown log json xml yml yaml toml ini conf env sh bat ps1 sql html htm css js mjs ts tsx jsx svelte vue py rb rs go java kt swift c h cpp hpp cs php lua srt vtt",
  zip: "zip cbz tar gz tgz bz2 xz zst 7z rar iso dmg apk jar deb rpm",
};

const kinds = new Map(
  Object.entries(endings).flatMap(([kind, all]) =>
    all.split(" ").map((end) => [end, kind as Kind]),
  ),
);

/** "Boat.JPG" is "Boat" and ".JPG". What begins with a dot has no ending. */
export function split(name: string): [string, string] {
  const dot = name.lastIndexOf(".");
  return dot > 0 && name.length - dot <= 10 ? [name.slice(0, dot), name.slice(dot)] : [name, ""];
}

const endingOf = (name: string) => split(name)[1].slice(1).toLowerCase();

/** With these endings, the name says it better than the bytes: a table can be only text or a zip. */
const better: Partial<Record<FileKind, string>> = {
  text: "csv tsv svg rtf",
  zip: `${endings.doc} ${endings.sheet}`,
  doc: endings.sheet,
  video: endings.sound,
  sound: endings.video,
};

export function kindOf({ name, fileKind }: Named): Kind {
  const ending = endingOf(name);
  const isBetter = !fileKind || better[fileKind]?.split(" ").includes(ending);
  return isBetter ? (kinds.get(ending) ?? fileKind ?? "other") : fileKind;
}

/** What every browser can draw by itself. Without an ending that we know, it may try. */
export const isDrawn = ({ name, fileKind }: Named) => {
  const ending = endingOf(name);
  const isKnown = /^(jpe?g|png|gif|webp|avif|svg|bmp|ico)$/.test(ending);
  return isKnown || (fileKind === "picture" && !kinds.has(ending));
};

/** Something that can be read, and so be about the same as another one. */
export const hasWords = (file: Named) => /^(pdf|doc|sheet|text)$/.test(kindOf(file));

/** As small as an icon, a page is only white. */
export const isPage = (file: Named) => /^(pdf|doc|sheet)$/.test(kindOf(file));

/** Drawn with lines. The server makes no pictures of these, and the browser needs none. */
export const isDrawing = ({ name }: Named) => /^(svg|ico)$/.test(endingOf(name));

/** What can be turned and cut. Not what moves or is drawn with lines, and not the raw data of a camera. */
export const isEditable = (file: Named) =>
  kindOf(file) === "picture" &&
  /^(|jpe?g|png|webp|avif|bmp|hei[cf]|tiff?)$/.test(endingOf(file.name));

export const isMarkdown = ({ name }: Named) => /^(md|markdown|mdx)$/.test(endingOf(name));

/** Lines that somebody counts. Everything else is a text for reading. */
export const isCode = ({ name }: Named) =>
  kinds.get(endingOf(name)) === "text" &&
  !/^(txt|md|markdown|mdx|log|srt|vtt)$/.test(endingOf(name));

/** Apple keeps its tables to itself. */
const isTable = (file: Named) => kindOf(file) === "sheet" && endingOf(file.name) !== "numbers";

/** What can be opened like a folder, whatever its name is. The other kinds of archives cannot. */
export const isZip = (item: Named & { isFolder: boolean }) =>
  !item.isFolder &&
  kindOf(item) === "zip" &&
  !/^(tar|t?gz|bz2|xz|zst|7z|rar|iso|dmg|deb|rpm)$/.test(endingOf(item.name));

/** What the server can make a PDF of. */
const isOffice = (file: Named) =>
  kindOf(file) === "doc" && /^(docx?|docm|odt|rtf|pptx?|pptm|odp)$/.test(endingOf(file.name));

export const isSlides = ({ name }: Named) => /^(ppt|pptx|pptm|odp|key)$/.test(endingOf(name));

/** What opens here. Everything else can only be downloaded, and so can much of what is in a zip. */
export const isShown = (file: Named & { hasLarge: boolean }, source: Source) => {
  const kind = kindOf(file);
  if (kind === "video" || kind === "sound") return !!source.film;
  if (kind === "sheet") return !!source.table && isTable(file);
  if (kind === "doc") return !!source.pdf && isOffice(file);
  return file.hasLarge || kind === "pdf" || kind === "text" || isDrawn(file);
};
