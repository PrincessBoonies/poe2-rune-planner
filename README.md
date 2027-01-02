# Rune Planner

A small overlay for Path of Exile 2 that plans an Expedition: which recipe to pick on each Verisium Remnant, and which Remnant to blow up **last**, so that the last one ends up with the best set of different runes. Opulent comes first, then the other runes that give better rewards.

When you see the rune bar of a Remnant, press F6. The program reads the bars on the screen and shows the plan in a small strip at the edge.

![The strip during play, and the same strip with buttons](docs/strip.png)

*Left: during play. Right: while you hold F9, with buttons.*

> This product isn't affiliated with or endorsed by Grinding Gear Games in any way.

## Install

1. Download `RunePlanner-Setup-….exe` from [Releases](https://github.com/PrincessBoonies/poe2-rune-planner/releases).
2. Run it. Windows may say "Windows protected your PC", because the file has no paid signature: click *More info*, then *Run anyway*. You need no administrator rights.
3. Set the game to *Windowed Fullscreen* and start Rune Planner from the start menu. Its window opens: minimize it while you play. Closing it ends the program.

To update, run the newer installer. To remove it, use Windows Settings > Apps.

You need 64-bit Windows 10 or 11 and a processor with AVX2 (most since 2015).

## Use

1. Keep the map overlay open (Tab). Its icons and its outline tell the program which Remnant is which.
2. Walk along the Remnants. When you see one or more complete rune bars, press F6. One Remnant on the screen is enough.
3. Press F6 again after a reroll, or after you picked a recipe. You can stand anywhere.
4. Blow up the gold one last. The order of the others does not matter.

With the map closed it works too. Only after a reroll it may ask which Remnant it is, because other runes are on it now.

| Key | What it does |
| --- | --- |
| F6 | read the screen |
| F7 | hide or show the strip |
| F9 | hold it to click the strip: skip or remove a Remnant, make one the last, choose another reward, correct a misread rune |

## How it decides

1. **The longest Remnant goes last**, because every rune more is one more wave of monsters. If several are equally long, the one with the best runes goes last.
2. **Every other Remnant passes on the best rune** that the last one does not have yet.
3. **Then it takes the best and longest recipe** of those that do this.

Which runes come first: Opulent > Power, Death, Bond > Time, Oath, Rebirth > Earth, Life, Sky, Soul, Ward > all others. One rune of a group counts as much as five runes of the next group. You can change this in the settings, also to "only the number counts".

More is in [How to use.txt](installer/How%20to%20use.txt).

## What it does on your PC

- **One picture per key press.** It takes one picture of the game when you press F6, reads it in a few hundredths of a second and throws it away. Nothing runs in between.
- **No picture is saved, nothing is sent.** Pictures stay in memory. The program keeps only small text files beside itself (your settings, the recipes you have) and does not use the internet.
- **The game's log file:** it looks only for the line that names the map you enter ("Generating level"), so that a new map starts a new list. `use_game_log = no` in `settings.txt` switches this off.
- It never presses keys, never moves the mouse, never reads the game's memory and never changes a game file.

Grinding Gear Games does not approve outside tools. This one keeps to their published rule of one screen reading per key press, but you use it at your own risk.

## Not tested yet

- This version was tested with real screenshots and videos of the game, but only briefly during live play.
- It was made for 2560×1440 and the normal map zoom. Other screen sizes are scaled and less tested, HDR is not tested.

If a rune is misread, please open an [issue](https://github.com/PrincessBoonies/poe2-rune-planner/issues). Before you add a screenshot, cut away chat and names.

## For developers

Written in Rust. `build.sh` (Git Bash, Rust 1.101.0 `x86_64-pc-windows-gnu`) makes `dist/RunePlanner.exe`. For every version tag, [release.yml](.github/workflows/release.yml) builds the program and the installer on GitHub, tries both out and puts the installer into the Releases section.

## Sources

- Recipes: [poe2db.tw](https://poe2db.tw/us/Runeshape_Combinations)
- Which recipes the game offers on which bar: [RankedBoost](https://rankedboost.com/path-of-exile-2/runeshape-combinations/)
- Which runes come first: the rune tier list on [poe2mt.com](https://poe2mt.com/app/expedition/runes)
- The rune pictures and names belong to Grinding Gear Games.
- Libraries: [Licenses.txt](installer/Licenses.txt)
