#!/usr/bin/env python3
"""Writes marbles/levels/<world>.txt: long, gentle levels dealt from each world's own pieces.

The files are the game's; this only saves writing the first draft of hundreds by hand. The same
script always writes the same files. `cargo test --test levels` rolls every one to its finish.
What a piece's line means is in marbles/src/level.rs.
"""

import pathlib
import random

# A piece, and what its line says. Each world leads with its own; the shared ones fill in.
PIECES = {
    "road": lambda r: f"road {r.randint(4, 8)} {r.choice([0.3, 0.5, 0.7])}",
    "pegs": lambda r: f"pegs {r.choice([7, 9, 11])} {r.choice([0.6, 0.8])}",
    "bridge": lambda r: f"bridge {r.randint(6, 10)} 0.3",
    "hammer": lambda r: f"hammer {r.randint(7, 9)} 0.6",
    "steps": lambda r: f"steps {r.randint(2, 4)}",
    "bare": lambda r: f"bare {r.randint(5, 7)} 0.3",
    "gap": lambda r: "gap",
    "belt": lambda r: f"belt {r.randint(6, 9)} 0.3 {r.choice([2, 2.5, 3])}",
    "back": lambda r: f"belt {r.randint(5, 7)} 0.5 -1.2",
    "shuttle": lambda r: f"shuttle {r.randint(7, 9)}",
    "sweeper": lambda r: "sweeper",
    "bumpers": lambda r: f"bumpers {r.choice([7, 9, 11])} {r.choice([0.6, 0.8])}",
    "table": lambda r: f"table {r.randint(8, 12)} {r.choice([0.8, 1.0])}",
    "glass": lambda r: f"glass {r.randint(5, 9)} {r.choice([0.2, 0.4])}",
    "jelly": lambda r: "jelly",
    "loop": lambda r: "loop",
    "wall": lambda r: f"wall {r.randint(2, 6)}",
    "drop": lambda r: f"drop {r.choice([3.6, 4, 4.6])}",
    "steel": lambda r: f"steel {r.randint(4, 7)} {r.choice([0.4, 0.8])}",
    "crab": lambda r: "crab",
    "roller": lambda r: "roller",
    "bird": lambda r: f"bird {r.randint(6, 8)} 0.5",
    "glove": lambda r: f"glove {r.randint(7, 9)} 0.6",
    "cut": lambda r: f"cut {r.randint(7, 9)} 0.6",
}

WORLDS = {
    "timber": (
        ["pegs", "bridge", "hammer", "steps", "cut", "gap", "bare"],
        ["First Roll", "Over the Bridges", "Hammer Time", "The Woodpile",
         "Two Ways Down", "Sawdust Trail", "The Long Plank", "Grandfather Clock"],
    ),
    "tin": (
        ["belt", "crab", "shuttle", "bird", "glove", "roller", "sweeper", "hammer", "back", "pegs"],
        ["Clock In", "The Moving Floor", "Round and Round", "Ferry Works",
         "Against the Grain", "Night Shift", "Overtime", "The Whole Factory"],
    ),
    "flipper": (
        ["bumpers", "table", "steps", "pegs", "gap", "cut"],
        ["Ding Ding", "Tilt a Little", "Extra Ball", "Lights and Bells",
         "Bumper Crop", "The Back Glass", "Multiball", "High Score"],
    ),
    "glass": (
        ["glass", "pegs", "bridge", "steps", "sweeper", "cut"],
        ["Mind the Panes", "The Hothouse", "Slip and Slide", "Dew Point",
         "Glass Bridges", "Hall of Ferns", "Clear Sailing", "The Crystal Palace"],
    ),
    "jelly": (
        ["jelly", "gap", "bumpers", "steps", "bridge", "shuttle"],
        ["Wobble", "Hop to It", "The Trifle", "Sugar Rush",
         "Pier Pressure", "Sprinkles", "Double Helping", "The Whole Dessert"],
    ),
    "magnet": (
        ["loop", "wall", "steel", "drop", "bridge", "gap", "pegs"],
        ["Attraction", "Up the Wall", "Loop the Loop", "Straight Down",
         "Opposites", "The Long Way Round", "Pull Yourself Together", "Full Polarity"],
    ),
}


def deal(world, n, name):
    r = random.Random(f"{world} {n}")
    own, _ = WORLDS[world]
    # The first levels meet one or two of the pieces; the last has them all.
    known = own[: 3 + n // 2]
    lines = [f"name {name}", f"world {world}", "road 5 0.4"]
    way, side, last, bag = "down", r.choice(["east", "west"]), None, []
    runs = 5 + n
    for run in range(runs):
        for _ in range(2 if way != "down" or run % 2 else 3):
            if not bag:
                bag = known + ["road"] * (1 + n // 4)
                r.shuffle(bag)
            pick = next((i for i, p in enumerate(bag)
                         if p != last and (p != "cut" or way == "down")
                         and (p != "drop" or way != "east")), None)
            piece = bag.pop(pick) if pick is not None else "road"
            # Its own way round needs the ground beside it.
            lines.append(PIECES[piece](r))
            last = piece
        if run == runs - 1:
            break
        if way == "down":
            way = side
            # Mostly on across the room, now and then back.
            side = side if r.random() < 0.35 else {"east": "west", "west": "east"}[side]
        else:
            way = "down"
        lines.append(way)
    if way == "down":
        lines.append("rest")
    return "\n".join(lines) + "\n"


def main():
    out = pathlib.Path(__file__).resolve().parent.parent / "marbles" / "levels"
    for world, (_, names) in WORLDS.items():
        levels = [deal(world, n, name) for n, name in enumerate(names)]
        (out / f"{world}.txt").write_text("\n".join(levels))


if __name__ == "__main__":
    main()
