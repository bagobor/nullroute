//! Debug command-line flag parsing.

use nullroute::debug::flags::parse;
use nullroute::rules::spawn::EnemyKind;

fn args(s: &str) -> Vec<String> {
    s.split_whitespace().map(String::from).collect()
}

#[test]
fn no_flags_means_normal_start() {
    let f = parse(&[]).unwrap();
    assert!(!f.skips_title());
    assert!(!f.god);
}

#[test]
fn full_capture_command_parses() {
    let f = parse(&args(
        "--sector 2 --god --spawn worm,rootkit --corruption 140 --viewpoint hall --screenshot out.png --frames 30 --weapon 3",
    ))
    .unwrap();
    assert_eq!(f.sector, Some(2));
    assert!(f.god);
    assert_eq!(f.spawn, vec![EnemyKind::Worm, EnemyKind::Rootkit]);
    assert_eq!(f.corruption, Some(100.0), "clamped to the corruption scale");
    assert_eq!(f.viewpoint.as_deref(), Some("hall"));
    assert_eq!(f.frames, 30);
    assert_eq!(f.weapon, Some(2), "weapon is 1-based on the command line");
    assert!(f.skips_title());
}

#[test]
fn bad_flags_are_rejected_with_a_reason() {
    assert!(
        parse(&args("--spawn dragon"))
            .unwrap_err()
            .contains("dragon")
    );
    assert!(parse(&args("--weapon 9")).is_err());
    assert!(parse(&args("--sector")).is_err());
    assert!(parse(&args("--frobnicate")).is_err());
}

#[test]
fn title_flag_keeps_the_title_screen() {
    let f = parse(&args("--sector 1 --title")).unwrap();
    assert!(!f.skips_title());
}

#[test]
fn menu_and_boss_flags_parse_and_menu_skips_the_title() {
    let f = parse(&args("--sector 3 --menu victory --boss-hp 0.4")).unwrap();
    assert_eq!(f.menu.as_deref(), Some("victory"));
    assert_eq!(f.boss_hp, Some(0.4));
    assert!(
        parse(&args("--menu inventory")).is_err(),
        "unknown screens are refused"
    );
    assert_eq!(
        parse(&args("--boss-hp 7")).unwrap().boss_hp,
        Some(1.0),
        "clamped"
    );
    assert!(parse(&args("--menu pause")).unwrap().skips_title());
}
