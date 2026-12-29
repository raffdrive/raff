import type { Component } from "svelte";
import type { Shortcut } from "./keys.ts";

export interface Entry {
  /** Choices from a list have none. */
  icon?: Component;
  text: string;
  /** Where it leads, or what it does. */
  href?: string;
  run?: () => void;
  isDanger?: boolean;
  /** The keyboard can do it too. */
  keys?: Shortcut;
  /** So much is behind it. */
  count?: string;
  /** One of several, and this is the one right now. */
  isOn?: boolean;
}

export interface Menu {
  /** Below this button, or where the mouse is. */
  at: Element | { x: number; y: number };
  /** What it is about, for a screen reader and as a title on the phone. */
  title: string;
  /** Groups with a line in between. */
  entries: Entry[][];
}

/** One menu for the whole app: there is never more than one open. */
class Open {
  now = $state.raw<Menu>();
}
export const menu = new Open();

/** For a right click: where the mouse is. From the keyboard or a finger that stays: at the thing itself. */
export const whereOf = ({ button, clientX: x, clientY: y, currentTarget }: MouseEvent) =>
  button === 2 ? { x, y } : (currentTarget as Element);
