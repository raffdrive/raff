import CalendarSearch from "@lucide/svelte/icons/calendar-search";
import Copy from "@lucide/svelte/icons/copy";
import Download from "@lucide/svelte/icons/download";
import Eye from "@lucide/svelte/icons/eye";
import FolderInput from "@lucide/svelte/icons/folder-input";
import FolderOpen from "@lucide/svelte/icons/folder-open";
import History from "@lucide/svelte/icons/history";
import Info from "@lucide/svelte/icons/info";
import Link from "@lucide/svelte/icons/link";
import PackageOpen from "@lucide/svelte/icons/package-open";
import Pencil from "@lucide/svelte/icons/pencil";
import RotateCcw from "@lucide/svelte/icons/rotate-ccw";
import Star from "@lucide/svelte/icons/star";
import StarOff from "@lucide/svelte/icons/star-off";
import TextSearch from "@lucide/svelte/icons/text-search";
import TagIcon from "@lucide/svelte/icons/tag";
import Trash from "@lucide/svelte/icons/trash-2";
import Users from "@lucide/svelte/icons/users";
import { goto } from "$app/navigation";
import { type Access, Level, type Tag } from "#lib/api/index.ts";
import type { Entry } from "#lib/menu.svelte.ts";
import { m } from "#lib/texts.ts";
import {
  type At,
  copyLink,
  download,
  type Line,
  remove,
  restore,
  setStar,
  type Source,
  unpack,
} from "./actions.ts";
import { hasWords, isZip } from "./kinds.ts";
import { daysAround, names, nothing, searchFor } from "./search.ts";

export type Question =
  | "rename"
  | "move"
  | "copy"
  | "share"
  | "versions"
  | "tags"
  | "details"
  | "end";

const levels = Object.values(Level);
export const may = (is: Level | undefined, wanted: Level) =>
  !!is && levels.indexOf(is) >= levels.indexOf(wanted);

/** What a list is about decides what it says about every file. */
export type About = "shared" | "recent" | "links" | "trash" | "storage";

/** Where files are shown, and what somebody may do there. */
export interface Place {
  about?: About;
  at: At;
  /** The file or folder that is open already. */
  opened?: string;
  /** For lines that do not say it themselves. */
  level?: Level;
  source: Source;
  /** Somebody with a public link only looks and downloads. */
  isVisitor: boolean;
  /** Where its name leads. */
  hrefOf: (item: Line) => string;
  /** Your own words on it, in their order. */
  tagsOf: (item: Line) => Tag[];
  /** The name of the folder it is in, in a list where that is not the open one. */
  homeOf: (item: Line) => string | undefined;
  open: (item: Line) => void;
  /** One of its lines as it is now, if they are not those of the list. */
  lineOf?: (id: string) => Line | undefined;
  /** With the place of these items, if it is another one than that of the list. */
  ask: (question: Question, items: Line[], place?: Place) => void;
}

/** Some lines of a list with the same reason to be there. */
export interface Part {
  id: "all" | "folders" | "files" | "inside" | "similar";
  lines: Line[];
  /** The answer to a question from before. The new one is on its way. */
  isOld?: boolean;
  /** There are more of these. An endless list goes on by itself. */
  more?: { text: string; run: () => void; isEndless?: boolean };
}

/** Neither a person nor a group may open it, but whoever has the public link. */
export const isLink = ({ person, group }: Access) => !person && !group;

/** The date that counts here. */
export const dateOf = (item: Line, { about }: Pick<Place, "about">) =>
  (about === "recent" && item.openedAt) || item.changedAt;

const when = (condition: boolean, ...entries: Entry[]) => (condition ? entries : []);

/** Everything that can be done with one file or with several. */
export function entriesFor(items: Line[], place: Place): Entry[][] {
  const [item] = items;
  if (!item) return [];
  const { at, source, ask, open } = place;
  const isOne = items.length === 1;
  const all = (level: Level) => items.every((one) => may(one.level ?? place.level, level));
  const isStarred = items.every((one) => one.isStarred);
  const own = !place.isVisitor;
  const question = (what: Question) => () => ask(what, items);
  if (place.about === "trash")
    return [
      [{ icon: RotateCcw, text: m.restore(), run: () => void restore(items) }],
      when(all("manage"), {
        icon: Trash,
        text: m.delete_forever(),
        isDanger: true,
        run: question("end"),
      }),
    ];
  return [
    [
      ...when(isOne && item.id !== place.opened, {
        icon: item.isFolder || isZip(item) ? FolderOpen : Eye,
        text: m.open(),
        run: () => open(item),
      }),
      ...when(own && isOne && item.hasLink && all("manage"), {
        icon: Link,
        text: m.copy_link(),
        run: () => void copyLink(item, question("share")),
      }),
      ...when(own && isOne && all("manage"), {
        icon: Users,
        text: m.share(),
        run: question("share"),
      }),
      ...when(
        own &&
          isOne &&
          isZip(item) &&
          !!(at ?? item.folder) &&
          may(place.level ?? item.level, "edit"),
        {
          icon: PackageOpen,
          text: m.unpack(),
          run: () => void unpack(item),
        },
      ),
      { icon: Download, text: m.download(), run: () => download(items, source) },
    ],
    [
      ...when(own && isOne && all("edit"), {
        icon: Pencil,
        text: m.rename(),
        keys: "rename",
        run: question("rename"),
      }),
      ...when(own && all("edit"), {
        icon: FolderInput,
        text: m.move(),
        keys: "move",
        run: question("move"),
      }),
      ...when(own, { icon: Copy, text: m.copy(), keys: "copy", run: question("copy") }),
      ...when(own, {
        icon: isStarred ? StarOff : Star,
        text: isStarred ? m.unstar() : m.star(),
        keys: "star",
        run: () => void setStar(items, !isStarred, at),
      }),
      ...when(own, { icon: TagIcon, text: m.tags(), keys: "tags", run: question("tags") }),
      ...when(own && isOne && !item.isFolder, {
        icon: History,
        text: m.versions(),
        run: question("versions"),
      }),
      ...when(own && isOne && !item.isFolder && hasWords(item), {
        icon: TextSearch,
        text: m.similar_files(),
        run: () => {
          names.set(`like${item.id}`, m.similar_to({ name: item.name }));
          void goto(searchFor({ ...nothing, like: item.id }));
        },
      }),
      ...when(own && isOne, {
        icon: CalendarSearch,
        text: m.days_around(),
        run: () => void goto(searchFor({ ...nothing, date: daysAround(item.changedAt) })),
      }),
      ...when(isOne, { icon: Info, text: m.details(), keys: "details", run: question("details") }),
    ],
    when(own && all("edit"), {
      icon: Trash,
      text: m.remove_file(),
      keys: "remove",
      isDanger: true,
      run: () => void remove(items, at),
    }),
  ];
}
