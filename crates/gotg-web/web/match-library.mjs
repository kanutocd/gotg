export const MATCH_LIBRARY_KEY = "gotg.completed-matches.v1";

export function createMatchLibrary({ storage, validateHistory, now = () => new Date(), random = Math.random }) {
  function read() {
    const raw = storage.getItem(MATCH_LIBRARY_KEY);
    if (raw === null) return { matches: [], invalidCount: 0 };
    const store = JSON.parse(raw);
    if (store?.format_version !== 1 || !Array.isArray(store.matches)) {
      throw new Error("Saved match library uses an unsupported format.");
    }
    const matches = [];
    let invalidCount = 0;
    for (const entry of store.matches) {
      try {
        if (typeof entry?.id !== "string" || !Number.isFinite(Date.parse(entry.completed_at))) {
          throw new Error("invalid match metadata");
        }
        const history = validateHistory(entry.history);
        if (entry.viewer !== history.viewer) throw new Error("viewer does not match history");
        matches.push({ ...entry, history });
      } catch {
        invalidCount += 1;
      }
    }
    return { matches, invalidCount };
  }

  function write(matches) {
    storage.setItem(MATCH_LIBRARY_KEY, JSON.stringify({ format_version: 1, matches }));
  }

  function save(historyJson) {
    if (!historyJson) return false;
    const history = validateHistory(JSON.parse(historyJson));
    const key = JSON.stringify(history);
    const { matches } = read();
    if (matches.some((entry) => JSON.stringify(entry.history) === key)) return true;
    const completedAt = now().toISOString();
    const id = `${Date.now()}-${history.viewer}-${random().toString(36).slice(2)}`;
    matches.unshift({ id, completed_at: completedAt, viewer: history.viewer, history });
    write(matches);
    return true;
  }

  function remove(id) {
    const { matches } = read();
    write(matches.filter((entry) => entry.id !== id));
  }

  return { read, save, remove };
}
