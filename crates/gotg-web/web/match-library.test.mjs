import assert from "node:assert/strict";
import test from "node:test";
import { createMatchLibrary, MATCH_LIBRARY_KEY } from "./match-library.mjs";

class MemoryStorage {
  values = new Map();

  getItem(key) { return this.values.get(key) ?? null; }
  setItem(key, value) { this.values.set(key, value); }
  removeItem(key) { this.values.delete(key); }
}

function fixture(viewer = "White") {
  return { version: 1, viewer, final_view: { state: { Finished: { Resigned: { player: "Black" } } } } };
}

function create(storage) {
  return createMatchLibrary({
    storage,
    validateHistory(history) {
      if (history?.version !== 1 || !["White", "Black"].includes(history.viewer)) {
        throw new Error("unsupported or invalid history");
      }
      return history;
    },
    now: () => new Date("2026-12-21T00:00:00.000Z"),
    random: () => 0.5,
  });
}

test("completed history persists once and reloads from browser storage", () => {
  const storage = new MemoryStorage();
  const firstPage = create(storage);
  const history = fixture();

  assert.equal(firstPage.save(null), false);
  assert.equal(firstPage.save(JSON.stringify(history)), true);
  assert.equal(firstPage.save(JSON.stringify(history)), true);
  assert.equal(JSON.parse(storage.getItem(MATCH_LIBRARY_KEY)).matches.length, 1);

  const reloadedPage = create(storage);
  const library = reloadedPage.read();
  assert.equal(library.matches.length, 1);
  assert.deepEqual(library.matches[0].history, history);
  assert.equal(library.matches[0].viewer, "White");
});

test("corrupt records are skipped while valid histories remain deletable", () => {
  const storage = new MemoryStorage();
  const library = create(storage);
  const valid = { id: "valid", completed_at: "2026-12-21T00:00:00.000Z", viewer: "White", history: fixture() };
  const corrupt = { id: "bad", completed_at: "not-a-date", viewer: "Black", history: { version: 90 } };
  storage.setItem(MATCH_LIBRARY_KEY, JSON.stringify({ format_version: 1, matches: [corrupt, valid] }));

  const loaded = library.read();
  assert.equal(loaded.invalidCount, 1);
  assert.deepEqual(loaded.matches.map((entry) => entry.id), ["valid"]);
  library.remove("valid");
  assert.deepEqual(library.read(), { matches: [], invalidCount: 0 });
});

test("unsupported library versions fail explicitly", () => {
  const storage = new MemoryStorage();
  storage.setItem(MATCH_LIBRARY_KEY, JSON.stringify({ format_version: 2, matches: [] }));
  assert.throws(() => create(storage).read(), /unsupported format/);
});
