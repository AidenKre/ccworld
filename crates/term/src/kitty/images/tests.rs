use super::*;

/// The exit's command for the images.
const DROP: &[u8] = b"\x1b_Ga=d,d=R,x=1667462912,y=1667463167,q=2\x1b\\";

#[test]
fn the_panic_hooks_delete_is_written_once_and_only_after_an_image_was_sent() {
    for (done, drew, want) in [
        (false, true, DROP),
        (true, true, b"".as_slice()),
        (false, false, b"".as_slice()),
    ] {
        let mut out = Vec::new();
        drop_once(&mut out, &AtomicBool::new(done), &AtomicBool::new(drew));
        assert_eq!(out, want, "done {done} drew {drew}");
    }
}

#[test]
fn a_cell_of_no_pixels_or_of_more_than_any_font_has_is_no_cell_size() {
    let cell = |window: (u16, u16)| {
        let images = Images {
            shown: true,
            window: Some(window),
            ..Images::default()
        };
        images.cell((10, 10))
    };
    assert_eq!(cell((2_560, 2_560)), Some((256, 256)));
    assert_eq!(cell((2_570, 2_560)), None);
    assert_eq!(cell((2_560, 2_570)), None);
    assert_eq!(cell((9, 200)), None);
    assert_eq!(cell((200, 9)), None);
    assert_eq!(cell((10, 10)), Some((1, 1)));
}
