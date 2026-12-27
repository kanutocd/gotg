---
title: Rules
description: Learn how to deploy, move, challenge, and win in Salpakan.
---

# Rules

Game of the Generals is played by two players on an 8-row by 9-column board.
Each player has 21 pieces with hidden ranks. The board uses row numbers 0–7 and
files A–I. White deploys at rows 0–2; Black deploys at rows 5–7. Rows 3–4
begin empty.

For background on the game, see [Game of the Generals on Wikipedia](https://en.wikipedia.org/wiki/Game_of_the_Generals "Opens in another tab"){:target="_blank" rel="noopener"}.
The reusable rules engine is published as
[`gotg-core` on crates.io](https://crates.io/crates/gotg-core).

## Deploy your army

Each player places all 21 pieces on distinct squares in their own three home
rows. The exact starting layout is up to the player; there are 27 squares in
the home zone, so six remain empty. The first piece in the deployment list is
the five-star General, followed by the remaining officers, six Privates, two
Spies, and the Flag. The clients also offer a random deployment option.

Ranks stay private during deployment and play. In hot-seat games, pass the
device only after the game covers the board. In server-hosted games, each
client receives its own view with the opponent's ranks masked.

## Take turns

Players alternate turns, beginning with the player chosen before deployment.
On a turn, move one piece exactly one square up, down, left, or right. Diagonal
moves, staying in place, and moving onto a friendly piece are not allowed.

Moving onto an enemy-occupied square starts a challenge. The referee announces
the outcome and removes the losing piece or pieces. The opponent's rank is not
shown as part of the result.

## Challenge outcomes

Higher officers defeat lower officers. From strongest to weakest, the ranks
are:

1. Five-star General
2. Four-star General
3. Three-star General
4. Two-star General
5. One-star General
6. Colonel
7. Lieutenant Colonel
8. Major
9. Captain
10. First Lieutenant
11. Second Lieutenant
12. Sergeant
13. Private

When identical ranks challenge, both pieces are eliminated, except that an
attacking Flag defeats a defending Flag.

The Spy defeats every officer and the Flag. A Private defeats a Spy, whether
the Spy is attacking or defending. Two Spies eliminate each other. A Flag
loses to any piece that attacks it; an attacking Flag defeats an opposing Flag.

## Win the game

You win by capturing the opposing Flag or by moving your Flag to the far back
rank: row 7 for White, row 0 for Black.

If your Flag reaches the far rank by winning a challenge, you win immediately.
If it moves there onto an empty square and no enemy piece is orthogonally
adjacent, you also win immediately. If an enemy piece is adjacent, the
opponent gets one turn to challenge the Flag. If the Flag survives that turn,
its owner wins. The adjacent enemy is allowed to move away instead of
challenging.
Moving their own Flag to your back rank on that turn does not beat the waiting
Flag.

## Resignation

Either player may resign at any time during a match, even when it is not their
turn. The opponent wins.

## Draws

A player may offer a draw. The game ends in a draw only if the other player
accepts; declining the offer continues play.
