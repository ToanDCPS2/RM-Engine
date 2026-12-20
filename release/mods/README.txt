RM Engine - mods folder
========================

Put Friday Night Funkin' mods here. RM Engine plays RM Engine mods, and
converts the other kinds into RM Engine mods:

  - V-Slice (Polymod) mods, the kind made for the official game (version 0.5
    and later). Converting translates their scripts (.hxc) into RM Engine's
    own scripting language, Mixtape (.tape).
  - Psych Engine mods (songs, characters, stages, weeks, menu art, and their
    Lua and HScript scripts translated to Mixtape). Mod support is still in
    active development, so some mods may not work right yet.

The example mod
---------------
"RM Engine Showcase" comes with the game. It's off until you turn it on (in
the launcher, or TAB in the game's main menu). It adds a story week of
Daddy Dearest's Erect songs on Nightmare, full of effects made with Mixtape
scripts. Its scripts/songs folder shows how each one is made: copy what you
like into your own mod. Turn Performance Mode off to see its shaders.

Installing a mod
----------------
1. Download the mod and unpack it (zip, 7z, ...).
2. Find the folder that has a file named _polymod_meta.json directly inside it.
3. Put that folder in here, so it looks like:

       mods/
         README.txt
         My Cool Mod/
           _polymod_meta.json
           data/
           images/
           scripts/
           ...

   Not mods/My Cool Mod/My Cool Mod/_polymod_meta.json (one level too deep),
   and not the zip file itself.
4. Start the game. A V-Slice or Psych Engine mod has to be converted before
   it plays: in the launcher click Convert on its row (or Convert all), or
   select it in the mods menu and press C. That makes a new folder next to
   it, "<Mod> (RM Engine)". The original is kept; delete it once you're happy
   with the new one. New RM Engine mods are turned on when first found.

Turning mods on and off, and load order
---------------------------------------
The launcher, which opens before the game, lists your mods: click a switch
to turn a mod on or off and use the arrows to change the load order.

In the game, on the main menu, press TAB to open the mods menu.

  - Up / Down (or the mouse)  pick a mod
  - SPACE (or the switch)     turn it on or off
  - [ and ]                   move it earlier or later in the load order
                              (Page Up / Page Down, or the buttons on the
                              right, do the same)
  - ENTER (or a click)        show a mod's details
  - ESC or TAB                leave the menu

Every mod shows its place in the order (#1, #2, ...). When two mods change
the same file, the one later in the order wins.

If you changed which mods are on, or their order, the game restarts when you
leave the menu, so everything loads with the new set. Your choices are saved
in mods.json in the game's data folder.

What works
----------
Mods' songs, charts, characters, stages, note styles, images, sounds and
scripts. Scripts run as Mixtape (.tape); a V-Slice mod's .hxc scripts are
translated when it's converted. A script that doesn't translate is listed in
the new mod's conversion-report.txt (it stays a .hxc and doesn't run).

RM Engine is a young custom engine: when a mod uses a V-Slice feature that
isn't there yet, that one thing does nothing and the rest of the mod carries on.
To see what was missed, run the game from a terminal with the environment
variable RUST_LOG=warn and read the warnings.

Making a character
------------------
The game has a character editor. On the main menu press ` (the key left of 1)
to open the debug menu, then pick CHARACTER EDITOR.

  - Start a new character, open one from the game or a mod, or import a
    Psych Engine character (.json): its sprite sheet is copied over.
  - Pick the sprite sheet with Browse. Each animation gets a prefix from the
    sheet (the Pick button lists them), optional frame indices, a speed and
    an offset. Drag the character, or use the arrow keys, to set offsets; the
    faded idle pose behind it helps line poses up.
  - The blue cross is where the camera looks. Drag it to move it.
  - The box under the preview lists anything that would stop the character
    working, in plain words.
  - Save writes data/characters/<id>.json into a mod (or makes a new mod for
    you). "Test in a song" plays it in a song right away; pause and pick
    "Return to Character Editor" to come back.
  - F1 lists every shortcut. Ctrl+Z / Ctrl+Y undo and redo. Your work is
    autosaved, and offered back if the game closes before you save.

What doesn't
------------
  - Psych Engine mods (they have a pack.json instead of _polymod_meta.json)
    can't run as they are. Convert one instead (see "Installing a mod").
    That makes a new RM Engine mod next to it, "<Mod> (RM Engine)",
    with its songs, characters, stages, story weeks and menu art, and its
    Lua and HScript scripts translated to Mixtape. Many Psych functions
    aren't supported yet; the new mod's conversion-report.txt lists them.
  - Mods that need a newer or older game than V-Slice may misbehave.
  - Mods that replace the game's code (.hx source mods compiled into a
    custom Funkin.exe) can't work; only scripted mods can.

For testing
-----------
RUSTED_MIC_MODS=FolderA,FolderB  loads only those folders (in that order) and
ignores the menu. RUSTED_MIC_MODS=none loads no mods.
RUSTED_MIC_MODS_DIR=<path>       reads mods from another folder.
