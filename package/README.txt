Rafx - Windows - GPL-3.0-or-later
==========================================================

Repository: https://github.com/FaelSemW/rafx

This package contains NO game files. You need your own copy of the game.

FIRST INSTALL
-------------
1. Extract the FULL zip anywhere (not inside the game's folder). You get a
   "Rafx" folder.
2. Run  configure.cmd  once and pick your game folder (the folder with
   the game's .exe in it). It writes game-dir.txt in
   %LOCALAPPDATA%\RafxVictory.
3. NVIDIA cards: raise the driver's shader heap once (prevents a common
   crash). From an Administrator PowerShell in Rafx\bin:
       .\rafx.exe nv-profile --mb 2048
   (or use the Rafx launcher, which does it with a button)
   AMD cards: nothing to install; series-s.cmd / series-x.cmd already
   enable what is safe. options.ini has the AMD-only switches.
4. Run  series-x.cmd  (Xbox Series X) or  series-s.cmd  (Series S,
   recommended for 6-12 GB VRAM cards).
5. The first start builds the shader cache. It is SLOW (it can take
   30-60 minutes on the landing screen). Let it finish once; later starts
   are fast. Don't close it halfway. Then press Enter (or Start / A) at the
   grey screen.

WHERE EVERYTHING IS
-------------------
%LOCALAPPDATA%\RafxVictory\cache   shader and pipeline cache
%LOCALAPPDATA%\RafxVictory\data    saves and settings (KEEP THIS)
%LOCALAPPDATA%\RafxVictory\logs    play.log of each launch
%LOCALAPPDATA%\RafxVictory\launcher.json   the launcher's settings

DON'T: delete data\ - it holds your SAVES. cache\ can be deleted (it is
rebuilt on the next start).

THE LAUNCHER
------------
Rafx.exe (the launcher) has the same job as this folder's scripts, with a
window: it finds the game, lets you pick Series S/X and the input, applies
the NVIDIA or AMD settings, and precompiles the shaders with Kuromi's
progress screen. Use whichever you prefer.

LICENSE
-------
GPL-3.0-or-later, see LICENSE.txt.
