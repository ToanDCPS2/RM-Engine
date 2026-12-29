RM Engine - mods folder
=======================

Put Friday Night Funkin' mods here. RM Engine plays RM Engine mods, and turns
the other kinds into RM Engine mods first:

  - Psych Engine mods (0.6, 0.7 and 1.0)
  - V-Slice mods, the kind made for the official game (0.5 and later)
  - Codename Engine mods (experimental)

The easy way: the launcher's Mod browser downloads, converts and installs mods
from GameBanana for you. Its Recommended tab lists the ones checked to run
fully, or nearly so with minor issues.

The example mod
---------------
"RM Engine Showcase" comes with the game. It's off until you turn it on, in the
launcher or with TAB on the game's main menu. It adds a story week of Daddy
Dearest's Erect songs on Nightmare, full of effects made with Mixtape scripts.
songs/<song>/nightmare/showcase.tape shows how each one is made: copy what you
like into your own mod. Turn Performance Mode off to see its shaders.

Installing a mod yourself
-------------------------
1. Download the mod and unpack it (zip, 7z, ...).
2. Put its folder in here, so it looks like this:

       mods/
         README.txt
         My Cool Mod/
           pack.json   (Psych)   or   _polymod_meta.json   (V-Slice)   ...

   Not mods/My Cool Mod/My Cool Mod/... (one level too deep), and not the zip
   file itself.
3. Convert it: in the launcher click Convert on its row (or Convert all), or
   pick it in the mods menu and press C. That makes a new folder next to it,
   "<Mod> (RM Engine)", which is on from then on. The original is left alone;
   delete it once you're happy with the new one.

conversion-report.txt in the new folder lists anything that couldn't be
converted.

Mods from RM Engine 0.6.0 or older
----------------------------------
They're marked as old and don't load until you update them.
Convert a Psych or Codename mod's original again. A mod made for RM Engine
itself has its own Convert button.

Turning mods on and off, and load order
---------------------------------------
The launcher, which opens before the game, lists your mods: click a switch to
turn a mod on or off, and use the arrows to change the load order.

In the game, press TAB on the main menu to open the mods menu:

  - Up / Down (or the mouse)  pick a mod
  - SPACE (or the switch)     turn it on or off
  - [ and ]                   move it earlier or later in the load order
  - C                         convert it
  - ENTER (or a click)        show its details
  - DEL                       uninstall it
  - ESC or TAB                leave the menu

When two mods change the same file, the later one in the order wins. Only one
Codename mod can be on at a time. If you changed anything, the game restarts
when you leave the menu.

Making your own
---------------
A mod is a folder here with a mod.json in it:

       { "title": "My Mod", "version": "1.0.0", "rm_engine": "0.7.1" }

Songs go in songs/<id>/, characters in characters/<id>/, stages in
stages/<id>/, story weeks in weeks/, and everything else in shared/. The game
folder next to this one is laid out the same way, so you can look at how the
game's own songs and characters are made.

The editors are in the debug menu: press ~ (the key left of 1) on the main
menu. RM Engine's README explains the layout, and lists every name a script
can use:  https://github.com/ToanDCPS2/RM-Engine

What doesn't work
-----------------
  - Mods that come as their own program (.exe): only what's in their files can
    be read.
  - Codename mods' scripted menus.
  - Some script-heavy mods still have things missing or out of place. To see
    what went wrong, run the game from a terminal with the environment variable
    RUST_LOG=warn.

For testing
-----------
RUSTED_MIC_MODS=FolderA,FolderB  loads only those folders and ignores the menu.
RUSTED_MIC_MODS=none             loads no mods.
RUSTED_MIC_MODS_DIR=<path>       reads mods from another folder.
