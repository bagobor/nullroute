# 100% VIBECODE, a winner of my local machine AI competition:
local models vs claude opus 5.5 high.
:)
Just for fun
Saving it there for future reference agains new upcoming models.

# NULL ROUTE

A first-person horror shooter set inside a compromised computer network. You are a
repair process sent into three infected sectors and the ring-0 core beneath them. The
only light you carry is your scan pulse, and it draws on the same energy as your guns.
Seal the breaches, read what the admins left behind, and remove the zero-day at the
bottom.

A vertical slice of about 15–20 minutes: three sectors and a boss arena. Everything you
see and hear is generated in code; there are no image or audio files.

## Build and run

Requires Rust **1.100.1**, pinned in `rust-toolchain.toml`. Bevy **0.20.1** is pinned
in `Cargo.toml`.

```sh
cargo run --release                  # play
cargo test                           # unit + integration tests (headless)
cargo clippy --all-targets -- -D warnings
```

The first launch after a build may stutter once while the GPU compiles shaders.

## Controls

| Action | Keys |
|---|---|
| Move | W A S D (or arrows) |
| Look | Mouse |
| Sprint | Shift |
| Dash (cooldown) | Space |
| Fire (hold to charge CHECKSUM) | Left mouse |
| Scan pulse | Right mouse or F |
| Interact (logs, terminals) | E |
| Weapons | 1–4, Q or mouse wheel to cycle |
| Pause | Esc |

Menus: W/S or the mouse to choose, Enter to select, A/D to adjust a value, Esc to go
back.

**Settings:** mouse sensitivity, volume and *reduce flashing*. Reduce flashing calms
corruption flicker, glitch tears and screen shake. Settings are saved to
`~/Library/Application Support/nullroute/settings.ron` on macOS,
`$XDG_CONFIG_HOME/nullroute/` (or `~/.config/nullroute/`) on Linux, and
`%APPDATA%\nullroute\` on Windows.

## How it plays

- **Darkness.** Rooms are near-black. A scan pulse sweeps a wave of light through the
  room and tags what it touches, but it costs *cycles*, the energy your weapons use.
- **Breaches** spawn enemies until you patch them. Press E at a breach to start a
  patch compiling (20–40 s, under waves) and stay within its radius until it finishes.
  Seal every breach to unlock the route out.
- **Corruption** climbs while breaches stay open: textures tear, lights flicker, audio
  detunes and the HUD starts to lie. Watch for readouts that don't add up.
- **Weapons:** PING (precise, self-reloading), FRAG (pellet spread), CHECKSUM (charged
  beam that pierces) and QUARANTINE (a cell that holds and hurts what is inside).
- **Enemies:** worms (swarm), trojans (disguised as cycles caches), ransomware (locks
  nearby caches until it dies), rootkits (invisible until scanned) and logic bombs.
- **Safe rooms** sit behind a firewall line. Nothing follows you in, and integrity
  slowly repairs.
- **The zero-day** has three phases. Each changes the arena: lit volleys, then darkness
  with teleports and a burning floor, then a closing ring and charges.

## Tuning

Gameplay values live in `assets/tuning.ron` and hot-reload while the game runs. Sector
layouts are in `assets/levels/*.ron`.

## Debug flags

Debug flags are compiled into dev builds. For a release build with them, use
`cargo run --release --features debug-tools -- <flags>`.

```text
--sector N          start in sector N (0 mail, 1 database, 2 gateway, 3 core)
--god               invulnerable
--all-weapons       own every weapon
--weapon N          equip weapon slot N (1-4)
--spawn KIND[,KIND] spawn enemies ahead (worm, trojan, ransomware, rootkit, bomb)
--spawn-dist M      distance for --spawn (default 6 m)
--corruption V      hold sector corruption at V (0..100)
--viewpoint NAME    place the camera at a named viewpoint from the sector file
--screenshot PATH   save a 1920x1080 offscreen screenshot after --frames, then exit
--frames N          frames before the screenshot (each frame = 1/60 s; default 90)
--scan-at N         fire a scan pulse at frame N
--interact-at N     press interact at frame N
--fire-from N       hold the trigger from frame N (until --fire-to N)
--bench N           measure N frames at 1080p, vsync off, log avg/p99/max, exit
--title             show the title screen even with other flags
--menu SCREEN       open pause, settings, dead or victory once play begins
--boss-hp F         start the zero-day at fraction F of its integrity
```

Examples:

```sh
cargo run -- --sector 3 --god --boss-hp 0.2              # straight to the boss's last phase
cargo run -- --sector 0 --viewpoint spool --scan-at 30 --frames 60 --screenshot captures/a.png
cargo run --release --features debug-tools -- --sector 2 --viewpoint start --bench 900
```

## Layout

- `src/rules/`: pure game rules, with no Bevy types in their logic (combat, scan,
  breaches, corruption, boss, pickups, encounters, …). Unit-tested in `tests/unit/`.
- `src/<feature>/`: one Bevy plugin per feature (player, weapons, enemies, breach,
  corruption, level, pickups, encounters, boss, hud, menus, audio, vfx, debug).
  Simulation runs in `FixedUpdate`; features talk through messages.
- `tests/integration/`: headless app tests (death and retry, ambushes, safe rooms, boss
  defeat leading to victory, pause menu).
- `production/qa/evidence/`: screenshots per stage.
- `design/game-brief.md`: the design record.

The studio template this project grew from is described in
`docs/STUDIO-TEMPLATE-README.md`.
