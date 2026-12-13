use super::*;
use rkvm_input::key::Keyboard::{
    LeftCtrl, LeftShift, RightCtrl, RightShift, Space, A, C, F3, F4, N1,
};
use rkvm_input::rel::RelEvent;

#[derive(Default)]
struct Recorder(Vec<(usize, Key, bool)>);
impl Repeater for Recorder {}
impl Output for Recorder {
    async fn create_device(&mut self, _: usize, _: Device) -> Result<(), Error> {
        Ok(())
    }
    async fn destroy_device(&mut self, _: usize) -> Result<(), Error> {
        Ok(())
    }
    async fn write(&mut self, id: usize, event: &Event) -> Result<(), Error> {
        if let Event::Key(e) = event {
            self.0.push((id, e.key, e.down))
        }
        Ok(())
    }
}

fn table(rows: &str) -> Table {
    parse(format!(r#"{{"tap-ms":200,"rules":[{rows}]}}"#).as_bytes()).unwrap()
}
fn mapper(rows: &str) -> Mapped<Recorder> {
    Mapped::new(Recorder::default(), watch::channel(table(rows)).1)
}
fn press(k: rkvm_input::key::Keyboard, down: bool) -> Event {
    Event::Key(KeyEvent {
        key: Key::Key(k),
        down,
    })
}
const SHIFT: &str = r#"{"from":"left-shift","trigger":"tap","to":"left-ctrl+space"}"#;

#[test]
fn validate_all_active_rows() {
    for rows in [
        r#"{"from":"x","to":"y"},{"from":"x","to":"z"}"#,
        r#"{"from":"y","to":"z","trigger":"tap"}"#,
        r#"{"from":"a","to":"z+b"}"#,
        r#"{"from":"a","to":"left-ctrl+left-ctrl"}"#,
        r#"{"from":"a","to":"bogus"}"#,
        r#"{"from":"b","to":"x","typo":true}"#,
        r#"{"from":"a","to":""}"#,
        r#"{"from":"left-shift","trigger":"tap","to":"none"}"#,
        r#"{"from":"left-shift","trigger":"map","to":"left-ctrl+"}"#,
    ] {
        let file = format!(r#"{{"rules":[{rows}]}}"#);
        assert!(parse(file.as_bytes()).is_err(), "{rows}");
    }
    assert!(parse(br#"{"rules":[],"tap-ms":55}"#).is_err());
    assert!(parse(br#"{"rules":[],"tap-ms":801}"#).is_err());
    assert_eq!(key("1").unwrap(), Key::Key(N1));
    assert!(
        parse(br#"{"rules":[{"from":"left-shift","trigger":"tap","to":"next-input"}]}"#).is_ok()
            == cfg!(target_os = "macos")
    );
    let map =
        table(r#"{"from":"f3","to":"none","enabled":false},{"from":"f3","to":"left-meta+c"}"#);
    assert_eq!(map.rules.len(), 1);
}

#[tokio::test]
async fn tap_is_immediate_and_sends_shortcut_after_release_only() {
    for ms in [40, 200, 201, 650] {
        let mut m = mapper(SHIFT);
        let start = Instant::now();
        m.handle(1, &press(LeftShift, true), start).await.unwrap();
        assert_eq!(m.inner.0, vec![(1, Key::Key(LeftShift), true)]);
        m.handle(
            1,
            &press(LeftShift, true),
            start + Duration::from_millis(10),
        )
        .await
        .unwrap();
        for _ in 0..2 {
            m.handle(
                1,
                &press(LeftShift, false),
                start + Duration::from_millis(ms),
            )
            .await
            .unwrap();
        }
        let mut expected = vec![
            (1, Key::Key(LeftShift), true),
            (1, Key::Key(LeftShift), false),
        ];
        if ms <= 200 {
            expected.extend(
                [
                    (LeftCtrl, true),
                    (Space, true),
                    (Space, false),
                    (LeftCtrl, false),
                ]
                .map(|(k, d)| (1, Key::Key(k), d)),
            );
        }
        assert_eq!(m.inner.0, expected);
        assert!(m.state.owners.is_empty());
    }
}

#[tokio::test]
async fn other_inputs_on_any_device_cancel_tap() {
    for other in [
        press(A, true),
        press(RightShift, true),
        Event::Key(KeyEvent {
            key: Key::Button(rkvm_input::key::Button::Left),
            down: true,
        }),
        Event::Rel(RelEvent {
            axis: RelAxis::WheelHiRes,
            value: 12,
        }),
    ] {
        let mut m = mapper(SHIFT);
        m.write(0, &press(LeftShift, true)).await.unwrap();
        m.write(4, &other).await.unwrap();
        m.write(0, &press(LeftShift, false)).await.unwrap();
        assert!(!m.inner.0.iter().any(|(_, k, _)| *k == Key::Key(Space)));
    }
    let mut m = mapper(SHIFT);
    for (k, d) in [
        (LeftCtrl, true),
        (LeftShift, true),
        (LeftCtrl, false),
        (LeftShift, false),
    ] {
        m.write(0, &press(k, d)).await.unwrap();
    }
    assert_eq!(m.inner.0.len(), 4);
}

#[tokio::test]
async fn overlapping_targets_share_ownership_without_recursion() {
    let mut m = mapper(
        r#"{"from":"f3","to":"left-ctrl+c"},{"from":"c","to":"x"},{"from":"f4","to":"none"}"#,
    );
    for (k, d) in [
        (LeftCtrl, true),
        (F3, true),
        (F4, true),
        (F4, false),
        (LeftCtrl, false),
        (F3, false),
    ] {
        m.write(0, &press(k, d)).await.unwrap();
    }
    assert_eq!(
        m.inner.0,
        [(LeftCtrl, true), (C, true), (C, false), (LeftCtrl, false)].map(|(k, d)| (
            0,
            Key::Key(k),
            d
        ))
    );
    assert!(m.state.owners.is_empty());
}

#[tokio::test]
async fn unplug_or_reload_never_fires_a_pending_tap() {
    let (tx, rx) = watch::channel(table(SHIFT));
    let mut m = Mapped::new(Recorder::default(), rx);
    m.write(0, &press(LeftShift, true)).await.unwrap();
    m.destroy_device(0).await.unwrap();
    m.write(0, &press(LeftShift, false)).await.unwrap();
    assert_eq!(m.inner.0.len(), 1); // Writer::drop owns the cleanup
    assert!(m.state.owners.is_empty());
    m.write(0, &press(LeftShift, true)).await.unwrap();
    tx.send(table(r#"{"from":"left-shift","to":"right-ctrl"}"#))
        .unwrap();
    m.write(0, &press(LeftShift, false)).await.unwrap();
    m.write(0, &press(LeftShift, true)).await.unwrap();
    tx.send(table("")).unwrap();
    m.write(0, &press(LeftShift, false)).await.unwrap();
    assert_eq!(
        &m.inner.0[1..],
        [
            (LeftShift, true),
            (LeftShift, false),
            (RightCtrl, true),
            (RightCtrl, false)
        ]
        .map(|(k, d)| (0, Key::Key(k), d))
    );
}

#[tokio::test]
async fn malformed_update_keeps_working_rules_and_delete_restores_identity() {
    let file = std::env::temp_dir().join(format!(
        "rkvm-map-{}-{}.json",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let (tx, rx) = watch::channel(Table::default());
    let mut previous = None;
    std::fs::write(&file, br#"{"rules":[{"from":"f4","to":"left-meta+c"}]}"#).unwrap();
    refresh(&file, &tx, &mut previous).await;
    assert_eq!(rx.borrow().rules.len(), 1);
    std::fs::write(&file, b"{invalid").unwrap();
    refresh(&file, &tx, &mut previous).await;
    assert_eq!(rx.borrow().rules.len(), 1);
    std::fs::remove_file(&file).unwrap();
    refresh(&file, &tx, &mut previous).await;
    assert_eq!(*rx.borrow(), Table::default());
}

#[test]
fn shared_names_match_the_documented_switch_keys() {
    for name in include_str!("../../../switch-keys.md")
        .lines()
        .filter_map(|s| s.strip_prefix("- `").and_then(|k| k.strip_suffix('`')))
    {
        key(name).unwrap();
    }
}
