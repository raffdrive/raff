import { defaultKeymap, history, historyKeymap, indentWithTab } from "@codemirror/commands";
import {
  bracketMatching,
  HighlightStyle,
  indentOnInput,
  LanguageDescription,
  syntaxHighlighting,
} from "@codemirror/language";
import { languages } from "@codemirror/language-data";
import {
  findNext,
  findPrevious,
  getSearchQuery,
  highlightSelectionMatches,
  openSearchPanel,
  replaceAll,
  replaceNext,
  search,
  SearchQuery,
  setSearchQuery,
} from "@codemirror/search";
import { Compartment, EditorState, type Extension, RangeSetBuilder } from "@codemirror/state";
import {
  Decoration,
  drawSelection,
  EditorView,
  highlightActiveLine,
  highlightSpecialChars,
  keymap,
  lineNumbers,
  ViewPlugin,
} from "@codemirror/view";
import { tags } from "@lezer/highlight";

import { anyOf } from "./reading.svelte.ts";

export interface Code {
  text: string;
  /** Its ending says in which language it is written. */
  name: string;
  /** Lines of code have numbers. Other texts are only long lines, from the right in Arabic. */
  isCode: boolean;
  /** Without it, nobody can write here. */
  onwrite?: () => void;
  /** So many places have the words, and this one is chosen. */
  onfound?: (found: Found) => void;
}
export interface Found {
  current: number;
  total: number;
}

/** Few colours, all from DESIGN.md: what was written by hand stands out, and remarks step back. */
const colours = HighlightStyle.define([
  { tag: [tags.comment, tags.meta], color: "var(--color-mute)" },
  { tag: [tags.keyword, tags.tagName, tags.heading], color: "var(--color-accent)" },
  { tag: [tags.heading, tags.strong], fontWeight: "600" },
  { tag: tags.emphasis, fontStyle: "italic" },
  { tag: [tags.string, tags.regexp, tags.link], color: "var(--color-second)" },
  { tag: [tags.number, tags.bool, tags.null, tags.atom], color: "var(--color-number)" },
]);

const look = EditorView.theme({
  "&": { height: "100%", backgroundColor: "var(--color-paper)", color: "var(--color-ink)" },
  "&.cm-focused": { outline: "none" },
  ".cm-scroller": {
    fontFamily: "var(--font-mono)",
    lineHeight: "1.6",
    overscrollBehavior: "contain",
  },
  ".cm-content": { padding: "1rem 0", caretColor: "var(--color-ink)" },
  ".cm-line": { padding: "0 1.25rem" },
  ".cm-cursor": { borderLeftColor: "var(--color-ink)" },
  ".cm-gutters": { backgroundColor: "var(--color-paper)", color: "var(--color-mute)", border: "0" },
  ".cm-lineNumbers .cm-gutterElement": { padding: "0 0.25rem 0 1rem", minWidth: "3rem" },
  ".cm-activeLine": { backgroundColor: "color-mix(in srgb, var(--color-panel) 60%, transparent)" },
  "&.cm-focused > .cm-scroller > .cm-selectionLayer .cm-selectionBackground, .cm-selectionBackground":
    { backgroundColor: "var(--color-selected)" },
  ".cm-selectionMatch, &.cm-focused .cm-matchingBracket": { backgroundColor: "var(--color-soft)" },
  ".cm-searchMatch": { backgroundColor: "var(--color-selected)" },
  ".cm-searchMatch-selected": {
    backgroundColor: "var(--color-gold)",
    color: "var(--color-gold-ink)",
  },
  ".cm-panels": { display: "none" },
});

/** Every line begins on the side of its own language. */
const sides = [
  EditorView.perLineTextDirection.of(true),
  ViewPlugin.define(
    (view) => ({
      lines: sidesOf(view),
      update({ view: now, docChanged, viewportChanged }) {
        if (docChanged || viewportChanged) this.lines = sidesOf(now);
      },
    }),
    { decorations: ({ lines }) => lines },
  ),
];
const auto = Decoration.line({ attributes: { dir: "auto" } });
function sidesOf(view: EditorView) {
  const lines = new RangeSetBuilder<Decoration>();
  for (const { from, to } of view.visibleRanges) {
    for (let at = from; at <= to;) {
      const line = view.state.doc.lineAt(at);
      lines.add(line.from, line.from, auto);
      at = line.to + 1;
    }
  }
  return lines.finish();
}

/** Which of the places with these words is chosen right now? */
function countOf(state: EditorState): Found {
  const query = getSearchQuery(state);
  const found = { current: 0, total: 0 };
  if (!query.valid) return found;
  const { from, to } = state.selection.main;
  const places = query.getCursor(state);
  for (let next = places.next(); !next.done; next = places.next()) {
    found.total += 1;
    if (next.value.from === from && next.value.to === to) found.current = found.total;
  }
  return found;
}

/** Goes to the next place with these words, from where somebody is. Without words it is over. */
export function lookFor(view: EditorView, words: string[], isExact: boolean) {
  const isOne = words.length < 2;
  const query = new SearchQuery({
    search: isOne ? (words[0] ?? "") : anyOf(words),
    caseSensitive: isExact,
    literal: isOne,
    regexp: !isOne,
  });
  openSearchPanel(view); // it is empty, but only with one are the words marked
  view.dispatch({
    effects: setSearchQuery.of(query),
    selection: { anchor: view.state.selection.main.from },
  });
  if (words.length) findNext(view);
}
export const lookOn = (view: EditorView, isBack: boolean) =>
  (isBack ? findPrevious : findNext)(view);
export function replace(view: EditorView, text: string, isAll: boolean) {
  const { search: words, caseSensitive, literal } = getSearchQuery(view.state);
  const query = new SearchQuery({ search: words, caseSensitive, literal, replace: text });
  view.dispatch({ effects: setSearchQuery.of(query) });
  (isAll ? replaceAll : replaceNext)(view);
}

/** Shows a text, with a page that somebody can write on if they may. */
export function show(box: HTMLElement, { text, name, isCode, onwrite, onfound }: Code): EditorView {
  const language = new Compartment();
  const writing: Extension = onwrite
    ? [
        history(),
        drawSelection(),
        indentOnInput(),
        highlightActiveLine(),
        keymap.of([...historyKeymap, ...defaultKeymap, ...(isCode ? [indentWithTab] : [])]),
        EditorView.updateListener.of(({ docChanged }) => docChanged && onwrite()),
      ]
    : [EditorState.readOnly.of(true), EditorView.editable.of(false)];
  const view = new EditorView({
    parent: box,
    doc: text,
    extensions: [
      look,
      language.of([]),
      syntaxHighlighting(colours),
      highlightSpecialChars(),
      highlightSelectionMatches(),
      bracketMatching(),
      search({ createPanel: () => ({ dom: document.createElement("div") }) }),
      EditorView.updateListener.of(({ startState, state, docChanged, selectionSet }) => {
        const isOther = getSearchQuery(startState) !== getSearchQuery(state);
        if (isOther || docChanged || selectionSet) onfound?.(countOf(state));
      }),
      isCode ? lineNumbers() : [sides, EditorView.lineWrapping],
      // A file from Windows ends its lines in another way, and that stays so.
      text.includes("\r\n") ? EditorState.lineSeparator.of("\r\n") : [],
      EditorView.contentAttributes.of({ "aria-label": name }),
      writing,
    ],
  });
  if (!onwrite) {
    view.scrollDOM.tabIndex = 0;
    view.scrollDOM.dataset.scrolls = "";
  }
  const known = LanguageDescription.matchFilename(languages, name);
  // Without its colours it is still the same text.
  void known?.load().then(
    (loaded) => view.dispatch({ effects: language.reconfigure(loaded) }),
    () => undefined,
  );
  return view;
}
