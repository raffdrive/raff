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
  closeSearchPanel,
  highlightSelectionMatches,
  openSearchPanel,
  search,
  searchKeymap,
  searchPanelOpen,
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
  runScopeHandlers,
  ViewPlugin,
} from "@codemirror/view";
import { tags } from "@lezer/highlight";
import { m } from "#lib/paraglide/messages.js";

export interface Code {
  text: string;
  /** Its ending says in which language it is written. */
  name: string;
  /** Lines of code have numbers. Other texts are only long lines, from the right in Arabic. */
  isCode: boolean;
  /** Without it, nobody can write here. */
  onwrite?: () => void;
  /** The search was opened or closed, with a key or its own button. */
  onsearch?: (isOpen: boolean) => void;
}

/** Few colours, all from DESIGN.md: what was written by hand stands out, and remarks step back. */
const colours = HighlightStyle.define([
  { tag: [tags.comment, tags.meta], color: "var(--color-mute)" },
  { tag: [tags.keyword, tags.tagName, tags.heading], color: "var(--color-accent)" },
  { tag: [tags.heading, tags.strong], fontWeight: "600" },
  { tag: tags.emphasis, fontStyle: "italic" },
  {
    tag: [tags.string, tags.number, tags.bool, tags.null, tags.regexp, tags.link],
    color: "var(--color-second)",
  },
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
  ".cm-panels": { backgroundColor: "var(--color-panel)", color: "var(--color-ink)", border: "0" },
  ".cm-panel.cm-search": { padding: "0.6rem 2.75rem 0.6rem 1rem", fontSize: "var(--text-small)" },
  ".cm-panel.cm-search .cm-textfield": {
    minHeight: "2.25rem",
    border: "1px solid var(--color-field)",
    borderRadius: "var(--radius-control)",
    backgroundColor: "var(--color-paper)",
    padding: "0 0.6rem",
    fontSize: "1em",
  },
  ".cm-panel.cm-search .cm-button": {
    minHeight: "2.25rem",
    border: "0",
    borderRadius: "var(--radius-control)",
    backgroundColor: "var(--color-soft)",
    backgroundImage: "none",
    padding: "0 0.75rem",
    color: "var(--color-soft-ink)",
    fontSize: "1em",
  },
  ".cm-panel.cm-search [name=close]": {
    insetInlineEnd: "0.75rem",
    top: "0.6rem",
    fontSize: "1.5em",
  },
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

const words = () =>
  EditorState.phrases.of({
    Find: m.search_for(),
    Replace: m.replace_with(),
    next: m.pdf_found_next(),
    previous: m.pdf_found_before(),
    all: m.match_all(),
    "match case": m.match_case(),
    regexp: m.match_pattern(),
    "by word": m.match_words(),
    replace: m.replace(),
    "replace all": m.replace_all(),
    close: m.close(),
  });

export const setSearch = (view: EditorView, isOpen: boolean) => {
  if (isOpen !== searchPanelOpen(view.state)) (isOpen ? openSearchPanel : closeSearchPanel)(view);
};

/** Shows a text, with a page that somebody can write on if they may. */
export function show(
  box: HTMLElement,
  { text, name, isCode, onwrite, onsearch }: Code,
): EditorView {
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
      words(),
      language.of([]),
      syntaxHighlighting(colours),
      highlightSpecialChars(),
      highlightSelectionMatches(),
      bracketMatching(),
      search({ top: true }),
      keymap.of(searchKeymap),
      EditorView.updateListener.of(({ startState, state }) => {
        const isOpen = searchPanelOpen(state);
        if (isOpen !== searchPanelOpen(startState)) onsearch?.(isOpen);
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
    // Its own keys only work where somebody can write.
    view.scrollDOM.addEventListener("keydown", (event) => {
      if (runScopeHandlers(view, event, "editor")) event.preventDefault();
    });
  }
  const known = LanguageDescription.matchFilename(languages, name);
  // Without its colours it is still the same text.
  void known?.load().then(
    (loaded) => view.dispatch({ effects: language.reconfigure(loaded) }),
    () => undefined,
  );
  return view;
}
