import { forwardRef, useImperativeHandle, useLayoutEffect, useRef } from "react";
import {
  Annotation,
  Compartment,
  EditorState,
  Facet,
  StateField,
  Transaction,
  type ChangeSpec,
} from "@codemirror/state";
import {
  Decoration,
  EditorView,
  ViewPlugin,
  keymap,
  placeholder as editorPlaceholder,
  type DecorationSet,
  type ViewUpdate,
} from "@codemirror/view";
import { defaultKeymap, history, historyKeymap } from "@codemirror/commands";
import { markdown } from "@codemirror/lang-markdown";
import { HighlightStyle, syntaxHighlighting, syntaxTree } from "@codemirror/language";
import { closeSearchPanel, openSearchPanel, search, searchKeymap } from "@codemirror/search";
import { tags } from "@lezer/highlight";
import { diffArrays, diffChars } from "diff";
import { insertedBreaks, lineEndings, parseSource, sourceFormat, sourceSlice } from "./lineEndings";
import "./editor.css";

type MarkdownEditorProps = {
  docId: string;
  value: string;
  onChange: (next: string) => void;
  placeholder?: string;
  ariaLabel: string;
  readOnly?: boolean;
  base?: string;
  autoFocus?: boolean;
};

export type EditorHandle = {
  focus(): void;
  find(): void;
  reveal(line: number): void;
  selection(): { from: number; to: number; text: string };
  replaceSelection(text: string): void;
};

const CACHE_SIZE = 12;
const MAX_CACHED_CHARACTERS = 3_000_000;
const cache = new Map<string, {
  state: EditorState;
  scroll: ReturnType<EditorView["scrollSnapshot"]>;
}>();
let cacheVersion = 0;

export function clearEditorCache() {
  cache.clear();
  cacheVersion++;
}

const settings = new Compartment();
const externalValue = Annotation.define<boolean>();
const draftBase = Facet.define<string, string | undefined>({ combine: (values) => values[0] });
const draftLine = Decoration.line({ class: "sops-draft-line" });
const listMarker = Decoration.mark({ class: "sops-list-marker" });

function draftDecorations(state: EditorState): DecorationSet {
  const base = state.facet(draftBase);
  if (!base || base.length > 500_000 || state.doc.length > 500_000) return Decoration.none;
  const current = state.doc.toJSON();
  const changes = diffArrays(base.split(/\r\n?|\n/), current, { maxEditLength: 800 });
  const changed = new Set<number>();
  let line = 1;

  if (!changes) return Decoration.none;
  for (let index = 0; index < changes.length; index++) {
    const part = changes[index];
    if (part.removed) {
      if (!changes[index + 1]?.added) changed.add(Math.min(line, current.length));
      continue;
    }
    const end = line + part.value.length;
    if (part.added) {
      for (; line < end; line++) changed.add(line);
    }
    line = end;
  }

  return Decoration.set(Array.from(changed, (number) => draftLine.range(state.doc.line(number).from)), true);
}

const draftLines = StateField.define<DecorationSet>({
  create: draftDecorations,
  update(decorations, transaction) {
    if (!transaction.docChanged && transaction.startState.facet(draftBase) === transaction.state.facet(draftBase)) {
      return decorations;
    }
    return draftDecorations(transaction.state);
  },
  provide: (field) => EditorView.decorations.from(field),
});

const markdownStyle = syntaxHighlighting(HighlightStyle.define([
  { tag: tags.heading1, class: "sops-heading-one" },
  { tag: tags.heading2, class: "sops-heading-two" },
  { tag: [tags.heading3, tags.heading4, tags.heading5, tags.heading6], class: "sops-heading-small" },
  { tag: tags.processingInstruction, class: "sops-markdown-mark" },
  { tag: tags.emphasis, class: "sops-emphasis" },
  { tag: tags.strong, class: "sops-strong" },
  { tag: tags.monospace, class: "sops-code" },
  { tag: [tags.link, tags.url], class: "sops-link" },
  { tag: tags.comment, class: "sops-comment" },
]));

function listLines(view: EditorView) {
  const ranges: ReturnType<Decoration["range"]>[] = [];
  const tree = syntaxTree(view.state);
  for (const { from, to } of view.visibleRanges) {
    tree.iterate({
      from,
      to,
      enter(node) {
        if (node.name !== "ListMark") return;
        const line = view.state.doc.lineAt(node.from);
        const prefix = view.state.sliceDoc(line.from, node.from);
        if (/\S/.test(prefix)) return;
        const markerWidth = Math.min(6, node.to - node.from + 1);
        ranges.push(Decoration.line({
          class: "sops-list-line",
          attributes: { style: `--sops-list-indent: ${markerWidth}ch` },
        }).range(line.from));
        ranges.push(listMarker.range(node.from, node.to));
      },
    });
  }
  return Decoration.set(ranges, true);
}

const listLayout = ViewPlugin.fromClass(class {
  decorations: DecorationSet;

  constructor(view: EditorView) {
    this.decorations = listLines(view);
  }

  update(update: ViewUpdate) {
    if (update.docChanged || update.viewportChanged || syntaxTree(update.startState) !== syntaxTree(update.state)) {
      this.decorations = listLines(update.view);
    }
  }
}, { decorations: (plugin) => plugin.decorations });

function editorSettings(props: MarkdownEditorProps) {
  return [
    EditorState.readOnly.of(Boolean(props.readOnly)),
    EditorView.editable.of(!props.readOnly),
    EditorView.contentAttributes.of({
      "aria-label": props.ariaLabel,
      ...(props.readOnly ? { tabindex: "0", "aria-readonly": "true" } : {}),
    }),
    props.placeholder ? editorPlaceholder(props.placeholder) : [],
    props.base === undefined ? [] : draftBase.of(props.base),
  ];
}

function syncValue(state: EditorState, value: string) {
  if (sourceSlice(state) === value) return;
  const source = parseSource(value);
  const current = state.doc.toString();
  const changes: ChangeSpec[] = [];
  if (current !== source.text) {
    const parts = diffChars(current, source.text, { maxEditLength: 400 });
    if (!parts) {
      let from = 0;
      while (from < current.length && current[from] === source.text[from]) from++;
      let end = current.length;
      let nextEnd = source.text.length;
      while (end > from && nextEnd > from && current[end - 1] === source.text[nextEnd - 1]) {
        end--;
        nextEnd--;
      }
      changes.push({ from, to: end, insert: source.text.slice(from, nextEnd) });
    } else {
      let offset = 0;
      for (const part of parts) {
        if (part.added) changes.push({ from: offset, insert: part.value });
        else {
          if (part.removed) changes.push({ from: offset, to: offset + part.value.length });
          offset += part.value.length;
        }
      }
    }
  }
  return state.update({
    changes,
    effects: sourceFormat(source),
    annotations: [Transaction.addToHistory.of(false), externalValue.of(true)],
  });
}

export const MarkdownEditor = forwardRef<EditorHandle, MarkdownEditorProps>(function MarkdownEditor(props, ref) {
  const { docId, value, onChange, base, ariaLabel, placeholder, readOnly } = props;
  const host = useRef<HTMLDivElement>(null);
  const viewRef = useRef<EditorView | null>(null);
  const latest = useRef(props);
  const callback = useRef(onChange);

  useLayoutEffect(() => {
    latest.current = props;
    callback.current = onChange;
  });

  useLayoutEffect(() => {
    if (!host.current) return;
    const initial = latest.current;
    const cached = cache.get(docId);
    const version = cacheVersion;
    cache.delete(docId);
    const source = parseSource(initial.value);
    let state = cached?.state ?? EditorState.create({
      doc: source.text,
      extensions: [
        settings.of(editorSettings(initial)),
        markdown({ addKeymap: false }),
        markdownStyle,
        listLayout,
        draftLines,
        lineEndings,
        search({ top: true }),
        history(),
        keymap.of([{ key: "Escape", run: closeSearchPanel }, ...searchKeymap, ...historyKeymap, ...defaultKeymap]),
        EditorView.lineWrapping,
      ],
    });
    let scroll = cached?.scroll;
    if (cached) {
      const sync = syncValue(state, initial.value);
      if (sync) {
        scroll = scroll?.map(sync.changes);
        state = sync.state;
      }
      state = state.update({ effects: settings.reconfigure(editorSettings(initial)) }).state;
    } else {
      state = state.update({ effects: sourceFormat(source) }).state;
    }

    const view = new EditorView({
      state,
      parent: host.current,
      scrollTo: scroll,
      dispatchTransactions(transactions, target) {
        target.update(transactions);
        if (transactions.some((transaction) => transaction.docChanged && !transaction.annotation(externalValue))) {
          callback.current(sourceSlice(target.state));
        }
      },
    });
    viewRef.current = view;
    if (initial.autoFocus) view.focus();

    return () => {
      if (version === cacheVersion) {
        cache.delete(docId);
        cache.set(docId, { state: view.state, scroll: view.scrollSnapshot() });
        let characters = Array.from(cache.values()).reduce((total, entry) => total + entry.state.doc.length, 0);
        for (const [id, entry] of cache) {
          if (cache.size <= CACHE_SIZE && characters <= MAX_CACHED_CHARACTERS) break;
          cache.delete(id);
          characters -= entry.state.doc.length;
        }
      }
      view.destroy();
      viewRef.current = null;
    };
  }, [docId]);

  useLayoutEffect(() => {
    viewRef.current?.dispatch({ effects: settings.reconfigure(editorSettings(latest.current)) });
  }, [ariaLabel, base, placeholder, readOnly]);

  useLayoutEffect(() => {
    const view = viewRef.current;
    if (!view) return;
    const sync = syncValue(view.state, value);
    if (sync) view.dispatch(sync);
  }, [docId, value]);

  useImperativeHandle(ref, () => ({
    focus() {
      viewRef.current?.focus();
    },
    find() {
      if (viewRef.current) openSearchPanel(viewRef.current);
    },
    reveal(line) {
      const view = viewRef.current;
      if (!view || !Number.isFinite(line)) return;
      const number = Math.min(view.state.doc.lines, Math.max(1, Math.trunc(line)));
      const { from } = view.state.doc.line(number);
      view.dispatch({ selection: { anchor: from }, effects: EditorView.scrollIntoView(from, { y: "start", yMargin: 20 }) });
      view.focus();
    },
    selection() {
      const view = viewRef.current;
      if (!view) return { from: 0, to: 0, text: "" };
      const { from, to } = view.state.selection.main;
      return {
        from: sourceSlice(view.state, 0, from).length,
        to: sourceSlice(view.state, 0, to).length,
        text: sourceSlice(view.state, from, to),
      };
    },
    replaceSelection(text) {
      const view = viewRef.current;
      if (!view || view.state.readOnly) return;
      const source = parseSource(text);
      const { from } = view.state.selection.main;
      view.dispatch(view.state.replaceSelection(source.text), {
        effects: insertedBreaks(from, source),
        userEvent: "input",
        scrollIntoView: true,
      });
    },
  }), []);

  return <div className="sops-markdown-editor" ref={host} />;
});
