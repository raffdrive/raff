/** What a file is, going by the ending of its name. Decides its icon and how it opens. */
export type Kind =
  | "pdf"
  | "doc"
  | "sheet"
  | "picture"
  | "video"
  | "sound"
  | "text"
  | "zip"
  | "other";

const endings: Record<Exclude<Kind, "other">, string> = {
  pdf: "pdf",
  doc: "doc docx odt rtf pages ppt pptx odp key epub",
  sheet: "xls xlsx ods csv tsv numbers",
  picture: "jpg jpeg png gif webp avif svg bmp ico heic heif tif tiff raw dng cr2 nef arw psd",
  video: "mp4 m4v mov webm mkv avi wmv mpg mpeg 3gp ogv",
  sound: "mp3 m4a aac wav flac ogg opus oga wma",
  text: "txt md markdown log json xml yml yaml toml ini conf env sh bat ps1 sql html htm css js mjs ts tsx jsx svelte vue py rb rs go java kt swift c h cpp hpp cs php lua srt vtt",
  zip: "zip tar gz tgz bz2 xz zst 7z rar iso dmg apk jar deb rpm",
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

export const kindOf = (name: string): Kind =>
  kinds.get(split(name)[1].slice(1).toLowerCase()) ?? "other";

/** What every browser can draw by itself. */
export const isDrawn = (name: string) =>
  /^\.(jpe?g|png|gif|webp|avif|svg|bmp|ico)$/i.test(split(name)[1]);

/** As small as an icon, a page is only white. */
export const isPage = (name: string) => kindOf(name) === "pdf";

/** Drawn with lines. The server makes no pictures of these, and the browser needs none. */
export const isDrawing = (name: string) => /^\.(svg|ico)$/i.test(split(name)[1]);

/** What opens here. Everything else can only be downloaded. */
export const isShown = ({ name, hasLarge }: { name: string; hasLarge: boolean }) =>
  hasLarge || isDrawn(name) || /^(video|sound|pdf|text)$/.test(kindOf(name));
