import { MapMode, StateEffect, StateField, type EditorState } from "@codemirror/state";
import { invertedEffects } from "@codemirror/commands";

type Ending = "\n" | "\r\n" | "\r";
type Break = { pos: number; ending: Ending };

export function parseSource(source: string) {
  const breaks: Break[] = [];
  let extra = 0;
  const text = source.replace(/\r\n?|\n/g, (ending, offset: number) => {
    breaks.push({ pos: offset - extra, ending: ending as Ending });
    extra += ending.length - 1;
    return "\n";
  });
  return { text, breaks, preferred: breaks[0]?.ending ?? "\n" };
}

const setFormat = StateEffect.define<{ breaks: Break[]; preferred: Ending }>();
export const restoreBreaks = StateEffect.define<Break[]>({
  map(breaks, changes) {
    return breaks.flatMap(({ pos, ending }) => {
      const mapped = changes.mapPos(pos, 1, MapMode.TrackAfter);
      return mapped !== null ? [{ pos: mapped, ending }] : [];
    });
  },
});

const formatField = StateField.define<{ preferred: Ending; breaks: Break[] }>({
  create: () => ({ preferred: "\n", breaks: [] }),
  update(format, transaction) {
    const replacement = transaction.effects.find((effect) => effect.is(setFormat));
    if (replacement?.is(setFormat)) return replacement.value;
    if (!transaction.docChanged) return format;

    const breaks = new Map<number, Ending>();
    for (const { pos, ending } of format.breaks) {
      const mapped = transaction.changes.mapPos(pos, 1, MapMode.TrackAfter);
      if (mapped !== null) breaks.set(mapped, ending);
    }
    transaction.changes.iterChanges((_fromA, _toA, fromB, _toB, inserted) => {
      for (let line = 1; line < inserted.lines; line++) {
        breaks.set(fromB + inserted.line(line).to, format.preferred);
      }
    });
    for (const effect of transaction.effects) {
      if (effect.is(restoreBreaks)) {
        for (const { pos, ending } of effect.value) breaks.set(pos, ending);
      }
    }
    return {
      preferred: format.preferred,
      breaks: Array.from(breaks, ([pos, ending]) => ({ pos, ending })).sort((a, b) => a.pos - b.pos),
    };
  },
});

export const lineEndings = [
  formatField,
  invertedEffects.of((transaction) => {
    if (!transaction.docChanged) return [];
    const removed: Break[] = [];
    const { breaks } = transaction.startState.field(formatField);
    let index = 0;
    transaction.changes.iterChangedRanges((from, to) => {
      while (index < breaks.length && breaks[index].pos < to) {
        const entry = breaks[index++];
        if (entry.pos >= from) removed.push(entry);
      }
    });
    return removed.length ? [restoreBreaks.of(removed)] : [];
  }),
];

export function sourceFormat(source: ReturnType<typeof parseSource>) {
  return setFormat.of({ breaks: source.breaks, preferred: source.preferred });
}

export function sourceSlice(state: EditorState, from = 0, to = state.doc.length) {
  const { breaks, preferred } = state.field(formatField);
  let index = 0;
  const text = state.doc.sliceString(from, to);
  return text.replace(/\n/g, (_match, offset: number) => {
    const pos = from + offset;
    while (index < breaks.length && breaks[index].pos < pos) index++;
    return breaks[index]?.pos === pos ? breaks[index++].ending : preferred;
  });
}

export function insertedBreaks(from: number, source: ReturnType<typeof parseSource>) {
  return restoreBreaks.of(source.breaks
    .filter(({ ending }) => ending !== "\n")
    .map(({ pos, ending }) => ({ pos: from + pos, ending })));
}
