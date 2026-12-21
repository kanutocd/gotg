export function deploymentControls(state) {
  const placed = Number.isInteger(state.placed) ? state.placed : 0;
  const unplaced = Number.isInteger(state.unplaced) ? state.unplaced : Math.max(0, 21 - placed);
  const canAutomate = Boolean(state.can_automate);
  const ordinal = Number.isInteger(state.candidate_ordinal) ? state.candidate_ordinal : 0;
  return {
    complete: placed === 21,
    canAutomate,
    unplaced,
    previousEnabled: canAutomate && ordinal > 0,
    nextEnabled: canAutomate,
    continueEnabled: placed === 21,
    discardEnabled: placed > 0,
  };
}

export function clickDeploymentSquare(game, deployment, selected, row, col) {
  const piece = deployment.find((item) => item.position.row === row && item.position.col === col);
  if (piece) {
    if (selected?.row === row && selected?.col === col) {
      game.set_notice("Piece deselected.");
      return null;
    }
    game.set_notice("Piece selected. Choose an empty home square to move it.");
    return { row, col };
  }
  if (selected) {
    game.move_deployment_piece(selected.row, selected.col, row, col);
    return null;
  }
  game.deploy(row, col);
  return null;
}

export function deploymentDragTargets(deployment, from, player) {
  if (!from || (player !== "White" && player !== "Black")) return [];
  const source = deployment.find((item) => item.position.row === from.row && item.position.col === from.col);
  const sourceInHome = player === "White" ? from.row <= 2 : from.row >= 5;
  if (!source || !sourceInHome) return [];
  const firstRow = player === "White" ? 0 : 5;
  const lastRow = player === "White" ? 2 : 7;
  const occupied = new Set(deployment.map(({ position }) => String(position.row) + "," + String(position.col)));
  const targets = [];
  for (let row = firstRow; row <= lastRow; row += 1) {
    for (let col = 0; col < 9; col += 1) {
      if (!occupied.has(String(row) + "," + String(col))) targets.push({ row, col });
    }
  }
  return targets;
}

export function updateDeploymentDragHighlights(squares, targets, hoveredSquare = null) {
  for (const square of squares) {
    const row = Number(square.dataset.row), col = Number(square.dataset.col);
    const isLegalTarget = targets.some((item) => item.row === row && item.col === col);
    square.classList.toggle("drag-target", isLegalTarget);
    square.classList.toggle("drag-hover", isLegalTarget && square === hoveredSquare);
  }
}

export function dragDeploymentPiece(game, deployment, from, to, player) {
  const legalTargets = deploymentDragTargets(deployment, from, player);
  if (!to || !legalTargets.some((target) => target.row === to.row && target.col === to.col)) return false;
  game.move_deployment_piece(from.row, from.col, to.row, to.col);
  return true;
}

export function setSmartDeploymentSettings(game, level, budget) {
  game.set_deployment_intelligence(level, budget);
}

export function navigateSmartDeployment(game, direction) {
  if (direction === "previous") game.previous_smart_deployment();
  else if (direction === "next") game.next_smart_deployment();
  else throw new Error("Unknown Smart deployment direction.");
}

export function removeSelectedDeploymentPiece(game, selected, confirm) {
  if (!selected || !confirm("Return this piece to the unplaced roster?")) return selected;
  game.remove_deployment_piece(selected.row, selected.col);
  return null;
}

export function discardDeployment(game, placed, confirm) {
  if (placed === 0 || !confirm("Discard all pieces in this deployment draft?")) return false;
  game.discard_deployment();
  return true;
}
