export function connectedNodeIds(
  activeId: string | null,
  edges: readonly { from: string; to: string }[],
): Set<string> {
  const ids = new Set<string>();
  if (!activeId) return ids;
  ids.add(activeId);
  for (const { from, to } of edges) {
    if (from === activeId || to === activeId) {
      ids.add(from);
      ids.add(to);
    }
  }
  return ids;
}
