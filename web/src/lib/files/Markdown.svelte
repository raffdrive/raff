<script module lang="ts">
  import MarkdownIt from "markdown-it";
  import { m } from "#lib/paraglide/messages.js";

  // A page inside the text is shown as letters, and dangerous links are not links. So nothing in a
  // file from somebody else can run here.
  const markdown = new MarkdownIt({ html: false, linkify: true });
  /** A picture from somewhere else would tell them who reads this. Its description stays. */
  markdown.disable("image");
  const rules = markdown.renderer.rules;
  const plain: NonNullable<typeof rules.link_open> = (tokens, index, options, _env, self) =>
    self.renderToken(tokens, index, options);
  rules.link_open = (tokens, index, ...more) => {
    const link = tokens[index]!;
    const isAway = /^(https?:|mailto:)/.test(String(link.attrGet("href")));
    if (isAway) {
      link.attrSet("target", "_blank");
      link.attrSet("rel", "noreferrer noopener");
    } else link.attrs = null; // it leads to a file beside this one, and we do not know which
    return plain(tokens, index, ...more);
  };
  // Every part begins on its own side, so Arabic and English can stand in one text.
  for (const part of [
    "paragraph",
    "heading",
    "blockquote",
    "bullet_list",
    "ordered_list",
    "table",
  ]) {
    rules[`${part}_open`] = (tokens, index, ...more) => {
      tokens[index]!.attrSet("dir", "auto");
      return plain(tokens, index, ...more);
    };
  }
  /** "[ ]" and "[x]" at the beginning of a line are a list of things to do. */
  const boxes = (html: string) =>
    html.replaceAll(/(<li>(?:\s*<p[^>]*>)?)\[([ xX])\] /g, (_, before, mark) => {
      const isDone = mark !== " ";
      const label = isDone ? m.task_done() : m.task_open();
      return `${before}<input type="checkbox" disabled${isDone ? " checked" : ""} aria-label="${label}"> `;
    });
</script>

<script lang="ts">
  let { text }: { text: string } = $props();
</script>

<div class="written wrap-anywhere">
  <!-- eslint-disable-next-line svelte/no-at-html-tags (see above) -->
  {@html boxes(markdown.render(text))}
</div>

<style>
  .written {
    font-size: var(--text-name);
    line-height: 1.65;

    :global {
      > * + *,
      li > * + * {
        margin-top: 0.9em;
      }
      h1,
      h2,
      h3,
      h4,
      h5,
      h6 {
        font-weight: 600;
        line-height: 1.3;
        text-wrap: balance;
      }
      h1 {
        font-size: var(--text-title);
      }
      h2 {
        font-size: var(--text-subtitle);
      }
      > * + :is(h1, h2, h3, h4, h5, h6) {
        margin-top: 1.6em;
      }
      ul {
        list-style: disc;
      }
      ol {
        list-style: decimal;
      }
      ul,
      ol {
        padding-inline-start: 1.6em;
      }
      li + li {
        margin-top: 0.3em;
      }
      li:has(> input, > p > input) {
        list-style: none;
        margin-inline-start: -1.4em;
      }
      li input {
        display: inline-grid;
        place-content: center;
        vertical-align: -0.2em;
        margin-inline-end: 0.35em;
        border: 1.5px solid var(--color-field);
        border-radius: 0.3em;
        width: 1.15em;
        height: 1.15em;
        appearance: none;
      }
      li input:checked {
        border-color: var(--color-accent);
        background: var(--color-accent);
      }
      li input:checked::before {
        transform: rotate(45deg) translate(-0.06em, -0.06em);
        border: solid var(--color-paper);
        border-width: 0 0.14em 0.14em 0;
        width: 0.3em;
        height: 0.6em;
        content: "";
      }
      a[href] {
        color: var(--color-accent);
        text-decoration: underline;
        text-underline-offset: 0.15em;
      }
      code {
        border-radius: var(--radius-icon);
        background: var(--color-panel);
        padding: 0.1em 0.35em;
        font-family: var(--font-mono);
        font-size: 0.9em;
      }
      pre {
        overflow-x: auto;
        border-radius: var(--radius-control);
        background: var(--color-panel);
        padding: 0.9em 1.1em;
        direction: ltr;
      }
      pre code {
        padding: 0;
        background: none;
      }
      blockquote {
        border-radius: var(--radius-control);
        background: var(--color-panel);
        padding: 0.7em 1.1em;
        color: var(--color-mute);
      }
      hr {
        border-color: var(--color-line);
      }
      table {
        display: block;
        overflow-x: auto;
        border-collapse: collapse;
      }
      th,
      td {
        border: 1px solid var(--color-line);
        padding: 0.4em 0.8em;
        text-align: start;
      }
      th {
        background: var(--color-panel);
        font-weight: 600;
      }
    }
  }
</style>
