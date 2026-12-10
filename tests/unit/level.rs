//! Sector files: parsing, validation and soft-lock checks.

use glam::IVec2;
use nullroute::rules::level_data::{LevelDef, MarkerKind, Tile};

/// The greybox test sector, compiled in as a fixture.
const GREYBOX: &str = include_str!("../../assets/levels/greybox.ron");

/// A minimal sector for edge cases: map rows are substituted into fixed metadata.
fn sector(rows: &[&str]) -> String {
    let map = rows
        .iter()
        .map(|r| format!("\"{r}\""))
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        r#"(
    name: "TEST", subtitle: "", accent: (1.0, 1.0, 1.0), ceiling: 3.0, fog_density: 0.07,
    drone: (base_hz: 55.0, color: 0.5),
    breaches: [], logs: [], ambushes: [], viewpoints: [],
    map: [{map}],
)"#
    )
}

#[test]
fn greybox_parses_and_has_no_soft_locks() {
    let def = LevelDef::parse(GREYBOX).expect("greybox parses");
    assert!(def.validate_flow().is_empty(), "{:?}", def.validate_flow());
    let start = def.player_start();
    assert_eq!(def.tile(start), Tile::Floor);
    assert!(
        def.markers
            .iter()
            .any(|m| matches!(m.kind, MarkerKind::Enemy(..))),
        "greybox has enemies"
    );
}

#[test]
fn missing_player_start_is_an_error() {
    let text = sector(&["#####", "#...#", "#####"]);
    assert!(LevelDef::parse(&text).is_err());
}

#[test]
fn locked_door_behind_its_own_token_is_reported() {
    // The token `q` sits behind door `Q`: the player can never get it.
    let locked = LevelDef::parse(&sector(&["########", "#P.QqX.#", "########"])).expect("parses");
    let problems = locked.validate_flow();
    assert!(
        problems.iter().any(|p| p.contains("token")),
        "soft lock must be detected: {problems:?}"
    );
    // Control: the same layout with the token before its door is fine.
    let ok = LevelDef::parse(&sector(&["########", "#PqQ.X.#", "########"])).expect("parses");
    assert!(ok.validate_flow().is_empty(), "{:?}", ok.validate_flow());
}

#[test]
fn racks_block_walking_but_not_sight() {
    let text = sector(&["#####", "#P=.#", "#####"]);
    let def = LevelDef::parse(&text).expect("parses");
    let grid = def.build_grid();
    let rack = IVec2::new(2, 1);
    assert!(grid.blocks_move(rack));
    let a = nullroute::rules::grid::Grid::center(IVec2::new(1, 1));
    let b = nullroute::rules::grid::Grid::center(IVec2::new(3, 1));
    assert!(grid.line_of_sight(
        glam::Vec3::new(a.x, 1.6, a.y),
        glam::Vec3::new(b.x, 1.6, b.y)
    ));
}

#[test]
fn every_shipped_sector_parses_and_has_no_soft_locks() {
    for src in nullroute::level::SECTOR_SOURCES {
        let def = LevelDef::parse(src).unwrap_or_else(|e| panic!("sector parses: {e}"));
        let problems = def.validate_flow();
        assert!(problems.is_empty(), "{}: {problems:?}", def.meta.name);
    }
}

#[test]
fn shipped_sectors_place_every_weapon_once_in_order() {
    use nullroute::rules::combat::WeaponSlot;
    // FRAG in sector 0, CHECKSUM in 1, QUARANTINE in 2: what `Run::fresh` assumes when
    // a debug run starts mid-way.
    let expect = [
        (0, WeaponSlot::Frag),
        (1, WeaponSlot::Checksum),
        (2, WeaponSlot::Quarantine),
    ];
    for (i, slot) in expect {
        let def = LevelDef::parse(nullroute::level::SECTOR_SOURCES[i]).expect("parses");
        assert_eq!(
            def.cells_of(MarkerKind::Weapon(slot)).len(),
            1,
            "{} should hold {slot:?}",
            def.meta.name
        );
    }
}

#[test]
fn boss_arena_has_a_boss_spawn_and_no_exit() {
    let def = LevelDef::parse(nullroute::level::SECTOR_SOURCES[3]).expect("arena parses");
    assert_eq!(def.cells_of(MarkerKind::BossSpawn).len(), 1);
    assert!(def.cells_of(MarkerKind::Exit).is_empty());
}
