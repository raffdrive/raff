import type { Device } from "#lib/api/index.ts";

/** Something that opens the files as a network drive. */
export const isProgram = ({ kind }: Device) => kind === "webdav";
