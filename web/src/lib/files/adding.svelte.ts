import FolderPlus from "@lucide/svelte/icons/folder-plus";
import FolderUp from "@lucide/svelte/icons/folder-up";
import Upload from "@lucide/svelte/icons/upload";
import type { Entry } from "#lib/menu.svelte.ts";
import { m } from "#lib/paraglide/messages.js";
import { type Found, uploads } from "./uploads.svelte.ts";

class Adding {
  /** A new folder in this one waits for its name. */
  folderIn = $state<string>();
}
export const adding = new Adding();

export const newFolder = (folder: string): Entry => ({
  icon: FolderPlus,
  text: m.new_folder(),
  run: () => (adding.folderIn = folder),
});

/** Files, and where the browser can do that, a whole folder. */
export const uploadEntries = (folder: string): Entry[] => [
  { icon: Upload, text: m.upload_files(), run: () => pick(folder, false) },
  ...("webkitdirectory" in HTMLInputElement.prototype
    ? [{ icon: FolderUp, text: m.upload_folder(), run: () => pick(folder, true) }]
    : []),
];

/** The browser asks which files. */
function pick(folder: string, webkitdirectory: boolean) {
  const input = document.createElement("input");
  Object.assign(input, { type: "file", multiple: true, webkitdirectory, hidden: true });
  // It has to be in the page, or Safari forgets it while somebody still chooses.
  document.body.append(input);
  input.addEventListener("cancel", () => input.remove());
  input.addEventListener("change", () => {
    void uploads.add(folder, picked([...(input.files ?? [])]), webkitdirectory);
    input.remove();
  });
  input.click();
}

async function* picked(files: File[]): AsyncIterable<Found> {
  for (const file of files) yield [file.webkitRelativePath || file.name, file];
}

/** What was dropped onto the page. The browser forgets it right after, so this begins at once. */
export function dropped({ items }: DataTransfer): AsyncIterable<Found> {
  // Other programs, like a mail program, can give a file that is in no folder.
  return inside([...items].flatMap((item) => item.webkitGetAsEntry() ?? item.getAsFile() ?? []));
}

async function* inside(entries: (FileSystemEntry | File)[]): AsyncIterable<Found> {
  for (const entry of entries) {
    if (entry instanceof File) {
      yield [entry.name, entry];
      continue;
    }
    const path = entry.fullPath.slice(1);
    if (entry.isFile) {
      const { file } = entry as FileSystemFileEntry;
      yield [path, await answerOf<File>(file.bind(entry))];
      continue;
    }
    yield [path, "folder"];
    const reader = (entry as FileSystemDirectoryEntry).createReader();
    let some: FileSystemEntry[] | undefined;
    do {
      // It gives a hundred at a time, and nothing after the last ones.
      some = await answerOf<FileSystemEntry[]>(reader.readEntries.bind(reader));
      if (some) yield* inside(some);
      else yield [path, undefined];
    } while (some?.length);
  }
}

/** Nothing if this device does not let us read it. */
const answerOf = <T>(ask: (done: (it: T) => void, fail: () => void) => void) =>
  new Promise<T | undefined>((resolve) => ask(resolve, () => resolve(undefined)));
