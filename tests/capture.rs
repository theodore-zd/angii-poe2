#![cfg(target_os = "linux")]

use angii::capture::select_window;

#[test]
fn targets_only_the_poe2_window() {
    let windows = br#"[
        {"id":5,"app_id":"steam","is_focused":true},
        {"id":8,"app_id":"steam_app_2694490","is_focused":false}
    ]"#;
    assert_eq!(select_window(windows).unwrap(), 8);
    assert!(select_window(br#"[{"id":5,"app_id":"steam","is_focused":true}]"#).is_err());
    assert!(
        select_window(
            br#"[
        {"id":5,"app_id":"steam_app_2694490","is_focused":false},
        {"id":8,"app_id":"steam_app_2694490","is_focused":false}
    ]"#
        )
        .is_err()
    );
}
