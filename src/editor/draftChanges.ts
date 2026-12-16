import { diffArrays } from "diff";

export type DraftChange = {
  firstLine: number;
  lastLine: number;
  before: string[];
  current: string[];
  edge?: "start" | "end";
};

export function draftChanges(base: string, current: string[]): DraftChange[] {
  const previous = base === "" ? [] : base.split(/\r\n?|\n/);
  const next = current.length === 1 && current[0] === "" ? [] : current;
  const parts = diffArrays(previous, next, { maxEditLength: 800 });
  if (!parts) return [];

  const groups: DraftChange[] = [];
  let line = 1;
  let group: DraftChange | undefined;
  for (const part of parts) {
    if (!part.added && !part.removed) {
      line += part.value.length;
      group = undefined;
      continue;
    }
    if (!group) {
      group = { firstLine: line, lastLine: line, before: [], current: [] };
      groups.push(group);
    }
    if (part.removed) {
      group.before = part.value;
    } else {
      group.current = part.value;
      line += part.value.length;
      group.lastLine = line - 1;
    }
  }

  for (const change of groups) {
    if (change.current.length) continue;
    if (change.firstLine > current.length) {
      change.firstLine = change.lastLine = current.length;
      change.edge = "end";
    } else {
      change.edge = "start";
    }
  }
  return groups;
}
