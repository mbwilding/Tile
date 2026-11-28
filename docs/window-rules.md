# Window rules

Each `rules` entry matches windows by `exe`, `class` and/or `title`, all case-insensitive
regular expressions; every matcher given must match. Rules apply in order, and a later match
overrides an earlier one. Writing any `rules` replaces the default rules. Single-quote the
patterns, so a backslash stays a backslash.

```yaml
rules:
  - exe: '^Spotify\.exe$'
    workspace: 9
  - class: '^#32770$'
    float: true
```

| Action | Effect |
| --- | --- |
| `float: true` | float instead of tiling (or `false` to tile a window that would float) |
| `workspace: n` | open on workspace `n` of the monitor it opens on (or the one a `monitor` rule names) |
| `monitor: n` | open on monitor `n` (from 0, left to right) |
| `decorations: true` | force the title bar on or off, overriding `general.decorations` |
| `ignore: true` | leave the window alone entirely |

`tile query windows` shows the `exe`, `class` and `title` of every managed window. The default
rules float standard dialogs and file operation progress windows, and ignore shell windows,
PowerToys and ShareX. Dialogs and fixed-size windows float even without a rule.

Without a `monitor` rule, windows already open at startup go to the monitor they are on, and new
ones to the monitor under the mouse.

## Games

With `general.ignore_games` on (the default) Tile leaves games alone, as if a rule ignored
them: they aren't tiled and get no border or rounded corners, so a fullscreen game keeps the
whole monitor. A window counts as a game when its program:

- was started by a game store or launcher still running: Steam, Battle.net, GOG Galaxy, the Epic
  Games Launcher, the EA app, Ubisoft Connect, the Riot Client, Amazon Games, itch, Playnite or
  Heroic;
- is installed in a store's library: Steam's `steamapps\common`, a game the Epic Games Launcher or
  GOG Galaxy installed, `GOG Games`, `XboxGames` or `EA Games`; or
- is one Windows itself has recognised as a game (for Game Bar and Game Mode).

The launchers themselves are always tiled: their own windows (the library, the store, their
browser helpers and sign-in windows) are never games, even when another launcher started them,
like the EA app opened by Steam.

A rule with `float` for a game's window manages it anyway (`float: false` tiles it, `float: true`
floats it), for a program that is wrongly taken for a game. Tile finds the games when their
windows open, so changing the setting applies to games started afterwards.
