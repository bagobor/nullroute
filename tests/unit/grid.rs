//! Grid collision, raycasts, line of sight and pathfinding.

use glam::{IVec2, Vec2, Vec3};
use nullroute::rules::grid::{CELL, FULL, FlowField, Grid};

/// A 6x6 room: solid border, open interior, one pillar at (3, 2).
fn room() -> Grid {
    let mut g = Grid::new(6, 6, 3.0);
    for y in 0..6 {
        for x in 0..6 {
            let edge = x == 0 || y == 0 || x == 5 || y == 5;
            g.set_base(IVec2::new(x, y), if edge { FULL } else { 0.0 });
        }
    }
    g.set_base(IVec2::new(3, 2), FULL);
    g
}

#[test]
fn circle_stops_at_wall_and_keeps_radius() {
    let g = room();
    let start = Grid::center(IVec2::new(1, 3));
    // Try to walk 10 m west into the border wall at x < CELL.
    let end = g.move_circle(start, Vec2::new(-10.0, 0.0), 0.35);
    assert!(end.x >= CELL + 0.35 - 1e-3, "pushed into wall: {end:?}");
    assert!((end.y - start.y).abs() < 1e-3, "slid sideways: {end:?}");
}

#[test]
fn fast_move_does_not_tunnel_through_pillar() {
    let g = room();
    let start = Grid::center(IVec2::new(2, 2));
    let end = g.move_circle(start, Vec2::new(5.0, 0.0), 0.35);
    assert!(end.x <= 3.0 * CELL - 0.35 + 1e-3, "tunnelled: {end:?}");
}

#[test]
fn raycast_hits_pillar_face_with_normal() {
    let g = room();
    let o = Grid::center(IVec2::new(1, 2));
    let hit = g
        .raycast(Vec3::new(o.x, 1.5, o.y), Vec3::X, 50.0)
        .expect("ray should hit the pillar");
    assert!((hit.point.x - 3.0 * CELL).abs() < 1e-3, "{hit:?}");
    assert!(
        hit.normal.x < -0.9,
        "normal should face the shooter: {hit:?}"
    );
}

#[test]
fn raycast_hits_floor_when_aimed_down() {
    let g = room();
    let o = Grid::center(IVec2::new(2, 3));
    let hit = g
        .raycast(Vec3::new(o.x, 1.5, o.y), Vec3::new(0.0, -1.0, 0.0), 10.0)
        .expect("floor");
    assert!((hit.dist - 1.5).abs() < 1e-3);
}

#[test]
fn line_of_sight_blocked_by_pillar_not_by_open_floor() {
    let g = room();
    let a = Grid::center(IVec2::new(1, 2));
    let b = Grid::center(IVec2::new(4, 2));
    let c = Grid::center(IVec2::new(4, 4));
    assert!(!g.line_of_sight(Vec3::new(a.x, 1.0, a.y), Vec3::new(b.x, 1.0, b.y)));
    let a2 = Grid::center(IVec2::new(1, 4));
    assert!(g.line_of_sight(Vec3::new(a2.x, 1.0, a2.y), Vec3::new(c.x, 1.0, c.y)));
}

#[test]
fn astar_routes_around_pillar() {
    let g = room();
    let path = g
        .astar(IVec2::new(2, 2), IVec2::new(4, 2), 500)
        .expect("path exists");
    assert_eq!(path.last(), Some(&IVec2::new(4, 2)));
    assert!(!path.contains(&IVec2::new(3, 2)));
}

#[test]
fn flow_field_points_downhill_to_goal() {
    let g = room();
    let goal = IVec2::new(4, 4);
    let f = FlowField::build(&g, goal, 1000);
    let mut c = IVec2::new(1, 1);
    for _ in 0..10 {
        if c == goal {
            break;
        }
        let n = f.next_cell(c).expect("every open cell has a next step");
        assert!(f.distance(n) < f.distance(c));
        c = n;
    }
    assert_eq!(c, goal);
    assert_eq!(
        f.distance(IVec2::new(3, 2)),
        None,
        "solid cells are unreachable"
    );
}
