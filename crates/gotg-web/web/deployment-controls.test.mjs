import test from "node:test";
import assert from "node:assert/strict";
import {
  clickDeploymentSquare,
  deploymentControls,
  deploymentDragTargets,
  updateDeploymentDragHighlights,
  discardDeployment,
  dragDeploymentPiece,
  navigateSmartDeployment,
  removeSelectedDeploymentPiece,
  setSmartDeploymentSettings,
} from "./deployment-controls.mjs";

function fakeGame() {
  const calls = [];
  return {
    calls,
    deploy: (...args) => calls.push(["deploy", ...args]),
    move_deployment_piece: (...args) => calls.push(["move", ...args]),
    set_notice: (...args) => calls.push(["notice", ...args]),
    set_deployment_intelligence: (...args) => calls.push(["settings", ...args]),
    previous_smart_deployment: () => calls.push(["previous"]),
    next_smart_deployment: () => calls.push(["next"]),
    remove_deployment_piece: (...args) => calls.push(["remove", ...args]),
    discard_deployment: () => calls.push(["discard"]),
  };
}

test("deployment controls derive completion and automation states", () => {
  assert.deepEqual(deploymentControls({ placed: 12, unplaced: 9, can_automate: true, candidate_ordinal: 0 }), {
    complete: false,
    canAutomate: true,
    unplaced: 9,
    previousEnabled: false,
    nextEnabled: true,
    continueEnabled: false,
    discardEnabled: true,
  });
  assert.equal(deploymentControls({ placed: 21, can_automate: true, candidate_ordinal: 1 }).complete, true);
});

test("dragging a deployed piece moves it only to an empty square in its home zone", () => {
  const game = fakeGame();
  const deployment = [
    { piece: "Spy", position: { row: 0, col: 0 } },
    { piece: "Flag", position: { row: 0, col: 1 } },
  ];
  assert.equal(dragDeploymentPiece(game, deployment, { row: 0, col: 0 }, { row: 1, col: 0 }, "White"), true);
  assert.equal(dragDeploymentPiece(game, deployment, { row: 0, col: 0 }, { row: 0, col: 1 }, "White"), false);
  assert.equal(dragDeploymentPiece(game, deployment, { row: 0, col: 0 }, { row: 3, col: 0 }, "White"), false);
  assert.deepEqual(game.calls, [["move", 0, 0, 1, 0]]);
});

test("deployment drag targets include only empty home-zone squares", () => {
  const deployment = [
    { piece: "Spy", position: { row: 0, col: 0 } },
    { piece: "Flag", position: { row: 0, col: 1 } },
  ];
  const targets = deploymentDragTargets(deployment, { row: 0, col: 0 }, "White");
  assert.equal(targets.length, 25);
  assert.equal(targets.some(({ row, col }) => row === 0 && col === 0), false);
  assert.equal(targets.some(({ row, col }) => row === 0 && col === 1), false);
  assert.equal(targets.some(({ row, col }) => row === 2 && col === 8), true);
  assert.equal(targets.some(({ row }) => row === 3), false);
  assert.deepEqual(deploymentDragTargets(deployment, { row: 0, col: 0 }, "Black"), []);
  const blackDeployment = [
    { piece: "Spy", position: { row: 5, col: 0 } },
    { piece: "Flag", position: { row: 5, col: 1 } },
  ];
  const blackTargets = deploymentDragTargets(blackDeployment, { row: 5, col: 0 }, "Black");
  assert.equal(blackTargets.length, 25);
  assert.equal(blackTargets.some(({ row, col }) => row === 7 && col === 8), true);
  assert.equal(blackTargets.some(({ row }) => row === 4), false);
});

test("legal targets and the hovered legal target get distinct classes", () => {
  const squares = [[0, 0], [0, 1], [0, 2], [3, 0]].map(([row, col]) => {
    const classes = new Set();
    return {
      dataset: { row: String(row), col: String(col) },
      classes,
      classList: { toggle(name, force) { if (force) classes.add(name); else classes.delete(name); } },
    };
  });
  const hovered = squares[1];
  updateDeploymentDragHighlights(squares, [{ row: 0, col: 1 }, { row: 0, col: 2 }], hovered);
  assert.equal(squares[1].classes.has("drag-target"), true);
  assert.equal(squares[1].classes.has("drag-hover"), true);
  assert.equal(squares[2].classes.has("drag-target"), true);
  assert.equal(squares[2].classes.has("drag-hover"), false);
  assert.equal(squares[0].classes.has("drag-target"), false);
  assert.equal(squares[3].classes.has("drag-target"), false);
  updateDeploymentDragHighlights(squares, []);
  assert.equal(squares[1].classes.size, 0);
});

test("square clicks support placement, partial-draft movement, and deselection", () => {
  const game = fakeGame();
  const deployment = [{ piece: "Spy", position: { row: 0, col: 0 } }];
  assert.equal(clickDeploymentSquare(game, deployment, null, 0, 1), null);
  assert.deepEqual(game.calls.at(-1), ["deploy", 0, 1]);
  assert.deepEqual(clickDeploymentSquare(game, deployment, null, 0, 0), { row: 0, col: 0 });
  assert.equal(clickDeploymentSquare(game, deployment, { row: 0, col: 0 }, 0, 1), null);
  assert.deepEqual(game.calls.at(-1), ["move", 0, 0, 0, 1]);
  assert.equal(clickDeploymentSquare(game, deployment, { row: 0, col: 0 }, 0, 0), null);
  assert.deepEqual(game.calls.at(-1), ["notice", "Piece deselected."]);
});

test("Smart settings and candidate navigation directly update the controller", () => {
  const game = fakeGame();
  setSmartDeploymentSettings(game, "strong", 128);
  navigateSmartDeployment(game, "previous");
  navigateSmartDeployment(game, "next");
  assert.deepEqual(game.calls, [["settings", "strong", 128], ["previous"], ["next"]]);
});

test("remove and discard confirmations preserve state when cancelled", () => {
  const game = fakeGame();
  const selected = { row: 1, col: 2 };
  assert.deepEqual(removeSelectedDeploymentPiece(game, selected, () => false), selected);
  assert.equal(discardDeployment(game, 5, () => false), false);
  assert.deepEqual(game.calls, []);

  assert.equal(removeSelectedDeploymentPiece(game, selected, () => true), null);
  assert.equal(discardDeployment(game, 5, () => true), true);
  assert.deepEqual(game.calls, [["remove", 1, 2], ["discard"]]);
  assert.equal(discardDeployment(game, 0, () => true), false);
});
