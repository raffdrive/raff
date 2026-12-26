import { SvelteSet } from "svelte/reactivity";
import type { Line } from "./actions.ts";

/** Which lines are selected, and which one the keyboard is at. */
export class Picked {
  readonly ids = new SvelteSet<string>();
  /** Where the keyboard is, and where a selection with Shift began. */
  active = $state<string>();
  #from: string | undefined;
  readonly #all: () => Line[];
  readonly items: Line[] = $derived.by(() => this.#all().filter(({ id }) => this.ids.has(id)));

  constructor(all: () => Line[]) {
    this.#all = all;
  }

  only(id: string) {
    this.ids.clear();
    this.ids.add(id);
    this.active = this.#from = id;
  }

  toggle(id: string) {
    if (!this.ids.delete(id)) this.ids.add(id);
    this.active = this.#from = id;
  }

  /** From where it began to this one, like in every list. */
  until(id: string) {
    const all = this.#all().map((item) => item.id);
    const ends = [all.indexOf(this.#from ?? id), all.indexOf(id)].toSorted((a, b) => a - b);
    this.ids.clear();
    for (const between of all.slice(Math.max(0, ends[0]!), ends[1]! + 1)) this.ids.add(between);
    this.active = id;
  }

  all() {
    for (const { id } of this.#all()) this.ids.add(id);
  }

  clear() {
    this.ids.clear();
  }
}
