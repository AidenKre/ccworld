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
