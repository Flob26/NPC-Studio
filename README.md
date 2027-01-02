<img src="assets/icon.png" width="96" alt="">

# NPC Studio

Restyle Skyrim SE's people without starting the game.

![NPC Studio with Lydia open](docs/npc-studio.jpg)

NPC Studio is a Windows program that works with Mod Organizer 2 and Vortex. Pick anyone in your load order, see their face in 3D, and change it. Your changes are saved as a mod of their own, `NPC Studio Output`, with one ESL-flagged plugin, `NPC Studio.esp`. Your other mods are not changed.

## What it does
- **Edit faces:** hair, beards, eyebrows, eyes, scars, war paint (also the tattoos mods add through RaceMenu), dirt, skin tone, makeup and face shape, with previews on the person.
- **Change outfits:** see the full body, and give someone a whole outfit or single pieces from your mods in the **Outfit** tab. It also shows which mod each thing comes from.
- **Choose between replacers:** see every face your mods have for someone side by side, and use the one you click.
- **RaceMenu presets:** put a preset on any NPC it fits.
- **Copy a look:** put the finished face of one person on another.
- **High poly heads:** give one person or a whole group the smoother head of High Poly Head. This is optional and needs that mod.
- **Restyle a group:** get suggestions for a whole town, hold or mod, and approve them person by person.
- **Filter the list:** by the base game, mods, locations or hairstyles.
- **Fix mismatched faces:** find replacer faces that another plugin partly hides, and repair them.

| Choose a face | Restyle a group |
| --- | --- |
| ![Three faces for Jenassa](docs/choose-a-face.jpg) | ![New looks for Grand Solitude](docs/restyle-a-group.jpg) |

## Install
1. Download NPC Studio from [Nexus Mods](https://www.nexusmods.com/skyrimspecialedition/mods/205970) and extract it to a folder of its own. It is a program, not a mod.
2. Follow the steps for your mod manager.

**Mod Organizer 2**
1. Make an empty mod, once: right-click the list of mods, choose **Create empty mod** (in some versions under **All Mods**), call it `NPC Studio Output` and tick it.
2. Add `NPC Studio.exe` to the executables and run it from there. Set the folder of that mod, inside MO2's `mods` folder, as the **Output Path** and press **Start NPC Studio**. It is remembered.
3. After the first save, press F5 in MO2, tick `NPC Studio.esp`, and keep it at the bottom of the plugin list.

**Updating:** replace the old files. If you extract to a new folder instead, change the NPC Studio entry in MO2 to the new exe, or MO2 keeps starting the old version. The mod with your saved faces is already filled in as the Output Path.

**Vortex**
1. Make an empty mod, once: on Vortex's Mods page, choose **Open > Open Mod Staging Folder** and make a new folder there called `NPC Studio Output`. Restart Vortex, press **Apply Changes** when it says that mods changed on disk, and enable the new mod.
2. Start `NPC Studio.exe`, set that folder as the **Output Path** and press **Start NPC Studio**. It is remembered.
3. After a save, deploy in Vortex and check that `NPC Studio.esp` is enabled on the Plugins page.
4. If Vortex asks about a file conflict with another NPC mod, let `NPC Studio Output` load after it.

Without a mod manager, NPC Studio saves into the game's Data folder or a folder you pick.

If you used 1.0.0 with Vortex, set the Output Path while your mods are deployed. The faces you saved move out of the Data folder and into the new mod when you press Start, and the files they replaced are put back.

NPC Studio needs Skyrim Special Edition or Anniversary Edition and a graphics driver with OpenGL 3.3. It is made for Mod Organizer 2 and Vortex, and for the Steam version of the game.

If something goes wrong, open an issue with the person's name, the mod their face comes from, and `NPC Studio log.txt`, which is next to the program. The log can contain folder names from your PC, so look through it first.

## Build
With a normal Rust install on Windows:

```
cargo build --release --bin npcstudio
```

GitHub also builds the Windows program from this source after every change. The files are at the bottom of each run's page under [Actions](https://github.com/Flob26/NPC-Studio/actions/workflows/build.yml) (you need to be signed in to GitHub). To check that a file was built there:

```
gh attestation verify "NPC Studio.exe" -R Flob26/NPC-Studio
```

## Options

- `--game <game folder> --instance <MO2 instance> --profile <name>` opens a profile without MO2.
- `--open <editor id>`, `--search <text>`, `--home <plugin>` set the starting view.
- `--output <folder>` saves somewhere else.
- `--start` skips the start page.
- `--whole 1` starts with the full body, `--tab outfit` with the Outfit tab.

## Source layout
- `src/bsa.rs, esp.rs, nif.rs, tri.rs, dds.rs` - readers for Skyrim's files
- `src/vfs.rs, setup.rs` - load order, archives, loose files (through MO2, or straight from an MO2 profile)
- `src/home.rs, start.rs, letters.rs` - finding the game and MO2 on any PC, which mod manager is used, letters of other languages
- `src/spot.rs, settings.rs, moving.rs, welcome.rs, give.rs` - where to save (a mod in MO2 or Vortex, a picked folder, or Data), what is remembered about it, taking edits of 1.0.0 out of Data, the start page, whether Vortex started the program
- `src/vortex.rs, below.rs, links.rs, standing.rs` - Vortex's list of deployed files, the faces of every mod in its staging folder, saving without changing files that other mods share, and whether the saved faces are in the game
- `src/face.rs` - NPC records, head parts, face morphs, skin tint layers
- `src/tattoos.rs` - the face tattoos that mods add through RaceMenu, read from their scripts, and who wears one (`NPC Studio/tattoos.txt`)
- `src/scene.rs` - one head: exported or rebuilt, with edits applied as differences
- `src/outfit.rs, whole.rs` - the full body: outfit, armour and body meshes on the skeleton, and that view and the Outfit tab in the window
- `src/wear.rs, closet.rs` - clothes that were picked for someone: an outfit record of their own in the plugin, what they can wear, and the menus for it
- `src/save.rs, safe.rs, espw.rs, nifw.rs, bc7.rs` - saving: plugin, face mesh and skin texture writers, with read-back checks; `safe.rs` keeps the files on disk whole (all or nothing, a good copy, one program at a time)
- `tools/check.py` - checks a saved mod the way the game reads it; shares no code with the program
- `src/faces.rs, chosen.rs` - every face the installed mods have for a person, and the one chosen for them (`NPC Studio/chosen faces.txt`)
- `src/whose.rs` - which mod the skin, hair, brows, eyes, beard and scars of a face come from
- `src/preset.rs, shelf.rs` - RaceMenu presets (`.jslot`): finding them, making a face from one, and the list in the window (`--presets 1` opens it for a test)
- `src/copy.rs, copying.rs, body.rs` - one person's look on another, the list for it in the window, and the body that goes with the face
- `src/high.rs, finer.rs, crowd.rs` - the finer head of High Poly Head under a finished face, for one person and for everyone in the list
- `src/render.rs` - OpenGL 3.3 renderer
- `src/main.rs, ui.rs, finish.rs` - the program window; `finish.rs` has saving, the bar on top and the finish screen; `homes.rs` the filter above the people (`hairs.rs`: everyone's hair); `walk.rs` next and previous person; `choose.rs` all faces of a person side by side (`--faces 1` opens it for a test); `group.rs` new looks for a whole group; `notices.rs` warnings (`--warn order,misfits,fix,newer` shows them for a test)
- `src/reset.rs` - everyone back to how the mods made them
- `src/suggest.rs` - suggests looks for a whole group: measures every hair, beard and brow, keeps to what suits the person, spreads the styles, lends faces to people nobody worked on
- `src/shades.rs, likes.rs, picks.rs` - names and order of the hair colors, the favorites file (`NPC Studio favorites.txt` beside the program), and both in the window
- `src/bin/probe.rs` - test tool: `colors`, `rebuild`, `solve`, `tint`, `audit`, `plain`, `pack`, `nifcopy`, `espcopy`, `savetest`, `swaptest`, `resave`, `misfits`, `repair`, `flagdiff`, `skins`, `versions`, `twins`, `oldtest` and `oldfuzz` (faces in the old mesh format), `hightest`, `manytest`, `copytest`, `combotest`, `againtest` (high poly heads and copied looks, alone, for many people, mixed and repeated), `choosetest` (all of these need `OUT` to be a new folder), `breaktest` (random mixed changes over several saves, also needs `OUT`), `cuttest` (`OUT` is a saved mod: a save cut off or refused at every step), `offtest` (`HAIR`, `PROFILE2`: a needed mod switched off for a while), `gaps` (people whose plugin and face file name different pieces), `fuzz` (damaged files through everything that reads them, about a minute; `SEED`, `MUCH`), `digest` (numbers to compare two versions of the readers), `outfits` (what everyone wears, and what could not be shown), `suggest` (before and after sheets), `suggesttest`, `saved`, `folk`, `forms`, `lineup`, `types`, `tattoos` (what was found), `tattootest` and `tattoocheck` (saving them, the second in a new run)

Files that a save replaces are kept in `NPC Studio/originals` inside the output mod.

## How it was made
The code was written by Claude (Anthropic's AI). The idea, the design decisions and the testing on a real modlist are iFlob's.

## License
Copyright (C) 2026 iFlob

NPC Studio is free software under the [GNU General Public License](LICENSE), version 3 or any later version. It comes without any warranty.

The libraries and fonts it contains have their own licenses, listed in [THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt). Put both files in every download.

NPC Studio contains no Skyrim files. The Elder Scrolls and Skyrim belong to Bethesda Softworks, which has no part in this program.

Mods in the pictures: [Northbourne NPCs of Whiterun Hold](https://www.nexusmods.com/skyrimspecialedition/mods/35404), [Jenassa DF Edition](https://www.nexusmods.com/skyrimspecialedition/mods/164775), [KS Hairdos SSE](https://www.nexusmods.com/skyrimspecialedition/mods/6817) and [Grand Solitude](https://www.nexusmods.com/skyrimspecialedition/mods/157506).
