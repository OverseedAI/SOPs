import { Facet, StateField, type EditorState } from "@codemirror/state";
import { Decoration, EditorView, ViewPlugin, WidgetType, type DecorationSet, type ViewUpdate } from "@codemirror/view";
import { diffWordsWithSpace } from "diff";
import { draftChanges, type DraftChange } from "./draftChanges";

export const draftBase = Facet.define<string, string | undefined>({ combine: (values) => values[0] });

const markerChanges = new WeakMap<Element, DraftChange>();
let nextPanelId = 0;

function changeLabel(change: DraftChange) {
  if (!change.current.length) {
    const count = change.before.length;
    const position = change.edge === "end" ? "after" : "before";
    return `Draft change: ${count} ${count === 1 ? "line" : "lines"} removed ${position} line ${change.firstLine}`;
  }

  const range = change.firstLine === change.lastLine
    ? `line ${change.firstLine}`
    : `lines ${change.firstLine} to ${change.lastLine}`;
  return `Draft change: ${range} ${change.before.length ? "edited" : "added"}`;
}

class DraftMarker extends WidgetType {
  constructor(readonly change: DraftChange) {
    super();
  }

  eq(other: DraftMarker) {
    return this.change === other.change;
  }

  toDOM(view: EditorView) {
    const button = view.dom.ownerDocument.createElement("button");
    button.type = "button";
    button.className = "sops-draft-marker";
    button.tabIndex = -1;
    button.setAttribute("aria-label", changeLabel(this.change));
    button.setAttribute("aria-expanded", "false");
    button.setAttribute("aria-keyshortcuts", "ArrowDown");
    if (this.change.edge) button.dataset.edge = this.change.edge;
    markerChanges.set(button, this.change);
    return button;
  }
}

function decorations(state: EditorState): DecorationSet {
  const base = state.facet(draftBase);
  if (base === undefined || base.length > 500_000 || state.doc.length > 500_000) return Decoration.none;
  const ranges = draftChanges(base, state.doc.toJSON()).flatMap((change) => {
    const marker = Decoration.widget({ widget: new DraftMarker(change), side: -1 });
    const lines = [];
    for (let line = change.firstLine; line <= change.lastLine; line++) {
      lines.push(marker.range(state.doc.line(line).from));
    }
    return lines;
  });
  return Decoration.set(ranges, true);
}

const draftLines = StateField.define<DecorationSet>({
  create: decorations,
  update(previous, transaction) {
    if (!transaction.docChanged && transaction.startState.facet(draftBase) === transaction.state.facet(draftBase)) {
      return previous;
    }
    return decorations(transaction.state);
  },
  provide: (field) => EditorView.decorations.from(field),
});

function renderExcerpt(panel: HTMLElement, change: DraftChange) {
  const doc = panel.ownerDocument;
  const before = change.before.join("\n");
  const current = change.current.join("\n");
  const smallReplacement = !!before && !!current && before.length + current.length <= 1_200
    && change.before.length <= 4 && change.current.length <= 4;
  const words = smallReplacement ? diffWordsWithSpace(before, current, { maxEditLength: 120 }) : undefined;

  for (const version of ["before", "current"] as const) {
    const removed = version === "before";
    const section = doc.createElement("div");
    section.className = `sops-draft-excerpt sops-draft-excerpt-${version}`;
    const label = doc.createElement("div");
    label.className = "sops-draft-label";
    label.textContent = removed ? "Before" : "Current";
    const body = doc.createElement("pre");
    if (!change[version].length || change[version].every((line) => line === "")) {
      body.className = "sops-draft-empty";
      const count = change[version].length;
      body.textContent = count === 0 ? "No text" : count === 1 ? "Blank line" : `${count} blank lines`;
    } else if (words) {
      for (const word of words) {
        if (removed ? word.added : word.removed) continue;
        if (word.added || word.removed) {
          const emphasis = doc.createElement(removed ? "del" : "ins");
          emphasis.textContent = word.value;
          body.append(emphasis);
        } else {
          body.append(word.value);
        }
      }
    } else {
      body.textContent = removed ? before : current;
    }
    section.append(label, body);
    panel.append(section);
  }
}

const markerInteraction = ViewPlugin.fromClass(class {
  private readonly listeners = new AbortController();
  private readonly panel: HTMLDivElement;
  private readonly doc: Document;
  private readonly win: Window;
  private anchor?: HTMLButtonElement;
  private pinned = false;
  private closeTimer?: number;

  constructor(private readonly view: EditorView) {
    this.doc = view.dom.ownerDocument;
    this.win = this.doc.defaultView!;
    this.panel = this.doc.createElement("div");
    this.panel.id = `sops-draft-preview-${++nextPanelId}`;
    this.panel.className = "sops-draft-preview";
    this.panel.setAttribute("role", "region");
    this.panel.tabIndex = -1;
    this.panel.hidden = true;
    view.dom.append(this.panel);

    const options = { signal: this.listeners.signal };
    const capture = { ...options, capture: true };
    view.dom.addEventListener("pointerover", this.pointerOver, options);
    view.dom.addEventListener("pointerout", this.pointerOut, options);
    view.dom.addEventListener("mousedown", this.mouseDown, capture);
    view.dom.addEventListener("click", this.click, options);
    view.dom.addEventListener("focusin", this.focusIn, options);
    view.dom.addEventListener("focusout", this.focusOut, options);
    view.dom.addEventListener("keydown", this.keyDown, capture);
    this.doc.addEventListener("pointerdown", this.outsidePointer, capture);
    this.doc.addEventListener("scroll", this.scroll, capture);
    this.win.addEventListener("resize", this.scroll, options);
    this.win.addEventListener("blur", this.scroll, options);
    queueMicrotask(() => {
      if (!this.listeners.signal.aborted) this.docViewUpdate();
    });
  }

  update(update: ViewUpdate) {
    if (!this.anchor) return;
    if (update.docChanged || update.startState.facet(draftBase) !== update.state.facet(draftBase)) {
      this.invalidate();
    }
  }

  docViewUpdate() {
    const seen = new Set<DraftChange>();
    for (const marker of this.view.contentDOM.querySelectorAll<HTMLButtonElement>(".sops-draft-marker")) {
      const change = markerChanges.get(marker);
      if (!change) continue;
      marker.tabIndex = seen.has(change) ? -1 : 0;
      seen.add(change);
    }
    if (this.anchor && !this.anchor.isConnected) this.invalidate();
  }

  destroy() {
    this.listeners.abort();
    this.dismiss();
    this.panel.remove();
  }

  private marker(target: EventTarget | null) {
    return target instanceof Element && markerChanges.has(target) && this.view.contentDOM.contains(target)
      ? target as HTMLButtonElement
      : undefined;
  }

  private inside(target: EventTarget | null) {
    return target instanceof Node && (this.anchor?.contains(target) || this.panel.contains(target));
  }

  private open(anchor: HTMLButtonElement) {
    this.win.clearTimeout(this.closeTimer);
    if (this.anchor === anchor) return;
    const change = markerChanges.get(anchor);
    if (!change) return;
    const keepExcerpt = this.anchor && markerChanges.get(this.anchor) === change;
    this.dismiss();
    this.anchor = anchor;
    anchor.setAttribute("aria-expanded", "true");
    anchor.setAttribute("aria-controls", this.panel.id);
    if (!keepExcerpt) {
      this.panel.replaceChildren();
      this.panel.setAttribute("aria-label", changeLabel(change));
      renderExcerpt(this.panel, change);
      this.panel.scrollTop = 0;
    }
    this.panel.hidden = false;
    this.position(anchor);
  }

  private position(anchor: HTMLButtonElement) {
    const gap = 8;
    const width = this.doc.documentElement.clientWidth;
    const height = this.doc.documentElement.clientHeight;
    const rect = anchor.getBoundingClientRect();
    this.panel.style.maxWidth = `${Math.max(0, width - 2 * gap)}px`;
    this.panel.style.maxHeight = `${Math.max(0, Math.min(height - 2 * gap, height * 0.55))}px`;
    const panel = this.panel.getBoundingClientRect();
    const rightFits = rect.right + panel.width <= width - gap;
    const leftFits = rect.left - panel.width >= gap;
    const preferredLeft = rightFits ? rect.right : leftFits ? rect.left - panel.width : rect.right;
    const preferredTop = rightFits || leftFits
      ? rect.top
      : rect.bottom + panel.height <= height - gap ? rect.bottom : rect.top - panel.height;
    const left = Math.max(gap, Math.min(preferredLeft, width - panel.width - gap));
    const top = Math.max(gap, Math.min(preferredTop, height - panel.height - gap));
    this.panel.style.left = `${left}px`;
    this.panel.style.top = `${top}px`;
  }

  private dismiss() {
    this.win.clearTimeout(this.closeTimer);
    this.anchor?.setAttribute("aria-expanded", "false");
    this.anchor?.removeAttribute("aria-controls");
    this.anchor = undefined;
    this.pinned = false;
    this.panel.hidden = true;
  }

  private invalidate() {
    const focused = this.inside(this.doc.activeElement);
    this.dismiss();
    if (focused) queueMicrotask(() => {
      const active = this.doc.activeElement;
      if (this.view.dom.isConnected && (active === this.doc.body || this.marker(active))) this.view.focus();
    });
  }

  private pointerOver = (event: PointerEvent) => {
    if (event.pointerType === "touch" || this.pinned) return;
    if (this.panel.contains(event.target as Node)) {
      this.win.clearTimeout(this.closeTimer);
      return;
    }
    const marker = this.marker(event.target);
    if (marker) this.open(marker);
  };

  private pointerOut = (event: PointerEvent) => {
    if (this.pinned || !this.inside(event.target) || this.inside(event.relatedTarget)) return;
    if (this.inside(this.doc.activeElement)) return;
    this.closeTimer = this.win.setTimeout(() => this.dismiss(), 160);
  };

  private mouseDown = (event: MouseEvent) => {
    if (event.button === 0 && this.marker(event.target)) event.preventDefault();
  };

  private click = (event: MouseEvent) => {
    const marker = this.marker(event.target);
    if (!marker) return;
    if (this.pinned && this.anchor && markerChanges.get(this.anchor) === markerChanges.get(marker)) {
      this.dismiss();
    } else {
      this.open(marker);
      this.pinned = true;
    }
  };

  private focusIn = (event: FocusEvent) => {
    const marker = this.marker(event.target);
    if (marker) this.open(marker);
  };

  private focusOut = (event: FocusEvent) => {
    if (this.inside(event.target) && !this.inside(event.relatedTarget)) this.dismiss();
  };

  private keyDown = (event: KeyboardEvent) => {
    const anchor = this.anchor;
    if (event.key === "Escape" && anchor) {
      event.preventDefault();
      event.stopPropagation();
      if (this.panel.contains(this.doc.activeElement)) anchor.focus({ preventScroll: true });
      this.dismiss();
    } else if (event.key === "ArrowDown") {
      const marker = this.marker(event.target);
      if (!marker) return;
      event.preventDefault();
      this.open(marker);
      this.panel.focus({ preventScroll: true });
    }
  };

  private outsidePointer = (event: PointerEvent) => {
    if (this.anchor && !this.inside(event.target) && !this.marker(event.target)) this.dismiss();
  };

  private scroll = (event: Event) => {
    const anchor = this.anchor;
    if (!anchor || (event.target instanceof Node && this.panel.contains(event.target))) return;
    if (event.type === "scroll" && this.doc.activeElement === anchor) {
      const marker = anchor.getBoundingClientRect();
      const editor = this.view.scrollDOM.getBoundingClientRect();
      if (marker.bottom > editor.top && marker.top < editor.bottom) {
        this.position(anchor);
        return;
      }
    }
    if (this.panel.contains(this.doc.activeElement) && anchor.isConnected) anchor.focus({ preventScroll: true });
    this.dismiss();
  };
});

export const draftMarkers = [draftLines, markerInteraction];
