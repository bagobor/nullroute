# NULL ROUTE — game brief

**Genre:** first-person horror shooter. **Engine:** Bevy 0.20.1 (Rust 2024).
**Length:** one 15–20 minute run: three sectors and a boss arena.
**Working title** was BREACH; renamed NULL ROUTE (a route that silently drops traffic —
where the player's process ends up).

## Premise

You are a security process injected into a compromised network. The network is drawn
as space: servers are rooms, racks are furniture, traffic is light. Something has been
breaking in through **breaches** — glowing tears that leak malware. You patch them, one
by one, while the place degrades around you.

## Pillars

1. **Dread from limited information.** It is dark. The scan pulse is your only real light
   and it costs the same energy your weapons use. Enemies announce themselves through
   sound and through tells you learn.
2. **Shooting feels good.** Recoil, a muzzle flash that lights the room, hit reactions,
   weighty synthesised sound, short hit-stop on kills.
3. **Cyberspace as a readable network metaphor.** Mail server, database, authentication
   gateway; breaches, patches, tokens, logs. Magenta static always means *the enemy*.

## Core loop

Explore a dark sector → scan to see → fight what the scan reveals → find a breach →
start a patch and hold the area for 20–40 s of escalating waves → seal it (corruption
drops) → when every breach in a sector is sealed the gate opens → next sector.

## Systems (one plugin each)

| System | Rule in one line | Source of numbers |
|---|---|---|
| Player | walk/sprint/dash, no jump; kinematic circle vs. grid | `assets/tuning.ron` `player` |
| Energy ("cycles") | one pool for scan + 3 weapons; trickles back up to a low cap | `energy`, `scan` |
| Weapons | PING (free, own regen buffer), FRAG, CHECKSUM (charged pierce), QUARANTINE (area denial) | `weapons` |
| Enemies | worm swarm, trojan disguise, ransomware locks, rootkit invisible-unless-scanned, logic bomb | `enemies` |
| Breach | patch compile with escalating waves; regresses if you leave | `breach` |
| Corruption | rises while breaches are open; tears, flicker, detune, glitch, HUD lies | `corruption` |
| Boss | zero-day, three phases that change the arena | `boss` |

Pure rules live in `src/rules/` (no Bevy) and are unit-tested in `tests/unit/`.

## Stages (playable after each)

1. Setup, grey-box room, movement, PING, worm.
2. Scan pulse + energy, darkness, fog, lighting.
3. Breaches, corruption and its effects.
4. Remaining weapons and enemies.
5. The three sectors, pickups, logs, doors.
6. Boss, menus, death/victory, pause, settings.
7. Polish: feel, audio mix, performance.
