use super::*;

/// The first two image ids.
const A: u32 = 1_667_462_912;
const B: u32 = A + 1;
/// The cells of these tests: a picture pixel is 5 device pixels each way.
const CELL: (u16, u16) = (10, 20);

/// A picture of one `shade`: two of another shade are two pictures.
fn picture(shade: u8, width: u16, height: u16) -> Arc<Picture> {
    let n = usize::from(width) * usize::from(height) * 4;
    Arc::new(Picture {
        width,
        height,
        rgba: vec![shade; n],
    })
}

fn sprite(key: u32, picture: &Arc<Picture>, x: i32, y: i32) -> Sprite {
    Sprite {
        key: (7, key),
        picture: Arc::clone(picture),
        x,
        y,
        z: 1,
        clip: None,
    }
}

fn written(layer: &mut Layer, sprites: Vec<Sprite>) -> String {
    let mut out = Vec::new();
    layer.set(sprites);
    layer.write(CELL, &mut out);
    String::from_utf8(out).unwrap()
}

/// The upload of `picture`, small enough for one chunk, as image `id`.
fn sent(id: u32, picture: &Picture) -> String {
    let (w, h) = picture.device(CELL);
    let data = base64(&zlib::pack(picture, CELL));
    assert!(data.len() <= CHUNK);
    format!("\x1b_Ga=t,f=32,o=z,s={w},v={h},i={id},q=2,m=0;{data}\x1b\\")
}

/// The upload of a 1 x 1 clear picture as image `id`.
fn one(id: u32) -> String {
    sent(id, &picture(0, 1, 1))
}

fn put(row: u32, col: u32, id: u32, p: u32, offset: (u32, u32)) -> String {
    let (x, y) = offset;
    format!("\x1b[{row};{col}H\x1b_Ga=p,i={id},p={p},X={x},Y={y},z=1,C=1,q=2\x1b\\")
}

fn gone(id: u32, p: u32) -> String {
    format!("\x1b_Ga=d,d=i,i={id},p={p},q=2\x1b\\")
}

#[test]
fn base64_pads_the_last_group() {
    assert_eq!(base64(b""), "");
    assert_eq!(base64(b"M"), "TQ==");
    assert_eq!(base64(b"Ma"), "TWE=");
    assert_eq!(base64(b"Man"), "TWFu");
    assert_eq!(base64(&[0xfb, 0xff, 0xfe, 0x01]), "+//+AQ==");
}

#[test]
fn a_picture_is_sent_deflated_at_the_size_of_the_cells() {
    // One clear picture pixel is 5 x 5 device pixels, 100 bytes; zlib reads this back as them.
    let want =
        format!("\x1b_Ga=t,f=32,o=z,s=5,v=5,i={A},q=2,m=0;eAFjYGBgQMfYxLCJYRPDJgYAAGQAAQ==\x1b\\");
    assert_eq!(one(A), want);
    let mut layer = Layer::default();
    let text = written(&mut layer, vec![sprite(0, &picture(0, 1, 1), 0, 0)]);
    assert_eq!(text, want + &put(1, 1, A, 1, (0, 0)));
}

#[test]
fn an_upload_is_cut_into_chunks_of_4096() {
    let mut layer = Layer::default();
    // No pixel like its neighbour, so nothing to copy but each pixel's own five across.
    let rgba: Vec<u8> = (0..32 * 30 * 4u32)
        .map(|i| u8::try_from(i * 7 % 251).unwrap())
        .collect();
    let big = Arc::new(Picture {
        width: 32,
        height: 30,
        rgba,
    });
    let text = written(&mut layer, vec![sprite(0, &big, 0, 0)]);
    let data = base64(&zlib::pack(&big, CELL));
    assert!(
        (2 * CHUNK + 1..=3 * CHUNK).contains(&data.len()),
        "{}",
        data.len()
    );
    let parts: Vec<&str> = data
        .as_bytes()
        .chunks(4096)
        .map(|c| std::str::from_utf8(c).unwrap())
        .collect();
    let want = format!(
        "\x1b_Ga=t,f=32,o=z,s=160,v=150,i={A},q=2,m=1;{}\x1b\\\x1b_Gm=1;{}\x1b\\\x1b_Gm=0;{}\x1b\\{}",
        parts[0],
        parts[1],
        parts[2],
        put(1, 1, A, 1, (0, 0)),
    );
    assert_eq!(text, want);
}

#[test]
fn two_placements_share_one_upload() {
    let mut layer = Layer::default();
    let dot = picture(0, 1, 1);
    // Picture pixel (23, 45) is device pixel (115, 225): cell (11, 11) and 5 in.
    let text = written(
        &mut layer,
        vec![sprite(0, &dot, 23, 45), sprite(1, &dot, 0, 3)],
    );
    let want = one(A) + &put(12, 12, A, 1, (5, 5)) + &put(1, 1, A, 2, (0, 15));
    assert_eq!(text, want);
}

#[test]
fn a_sprite_is_written_only_when_it_moves_or_changes_and_removed_when_gone() {
    let mut layer = Layer::default();
    let (dot, other) = (picture(0, 1, 1), picture(1, 1, 1));
    written(
        &mut layer,
        vec![sprite(0, &dot, 0, 0), sprite(1, &dot, 8, 0)],
    );
    let stand = vec![sprite(0, &dot, 0, 0), sprite(1, &dot, 8, 0)];
    assert_eq!(written(&mut layer, stand), "");
    let moved = vec![sprite(0, &dot, 0, 0), sprite(1, &dot, 9, 0)];
    assert_eq!(written(&mut layer, moved), put(1, 5, A, 2, (5, 0)));
    // Another picture under the same key: the old placement goes first.
    let turned = vec![sprite(0, &dot, 0, 0), sprite(1, &other, 9, 0)];
    let want = gone(A, 2) + &sent(B, &other) + &put(1, 5, B, 2, (5, 0));
    assert_eq!(written(&mut layer, turned), want);
    let fewer = vec![sprite(1, &other, 9, 0)];
    assert_eq!(written(&mut layer, fewer), gone(A, 1));
    // The freed id goes to the next newcomer, and the picture is still there to place.
    let more = vec![sprite(1, &other, 9, 0), sprite(2, &dot, 0, 0)];
    assert_eq!(written(&mut layer, more), put(1, 1, A, 1, (0, 0)));
}

#[test]
fn an_erased_screen_has_the_images_sent_again() {
    let mut layer = Layer::default();
    let dot = picture(0, 1, 1);
    let first = written(&mut layer, vec![sprite(0, &dot, 0, 0)]);
    layer.forget();
    assert_eq!(written(&mut layer, vec![sprite(0, &dot, 0, 0)]), first);
}

#[test]
fn a_new_picture_under_a_key_is_sent_and_placed_again() {
    let mut layer = Layer::default();
    written(&mut layer, vec![sprite(0, &picture(0, 1, 1), 0, 0)]);
    let same = vec![sprite(0, &picture(0, 1, 1), 0, 0)];
    assert_eq!(
        written(&mut layer, same),
        "",
        "an equal picture is the same one"
    );
    let wide = picture(0, 2, 1);
    let text = written(&mut layer, vec![sprite(0, &wide, 0, 0)]);
    assert_eq!(
        text,
        gone(A, 1) + &sent(B, &wide) + &put(1, 1, B, 1, (0, 0))
    );
    // The first is still held, so going back to it sends nothing.
    let back = vec![sprite(0, &picture(0, 1, 1), 0, 0)];
    assert_eq!(
        written(&mut layer, back),
        gone(B, 1) + &put(1, 1, A, 1, (0, 0))
    );
}

#[test]
fn a_picture_past_the_left_or_top_edge_is_cut() {
    let mut layer = Layer::default();
    let tile = picture(0, 4, 3);
    // 20 x 15 device pixels, 5 of them left of the window and 10 above it.
    let text = written(&mut layer, vec![sprite(0, &tile, -1, -2)]);
    let want = format!("\x1b[1;1H\x1b_Ga=p,i={A},p=1,x=5,y=10,w=15,h=5,X=0,Y=0,z=1,C=1,q=2\x1b\\");
    assert!(text.ends_with(&want), "{text:?}");
    let mut layer = Layer::default();
    for (x, y) in [(-4, 0), (0, -3)] {
        assert_eq!(written(&mut layer, vec![sprite(0, &tile, x, y)]), "");
    }
}

#[test]
fn a_clipped_sprite_shows_only_what_lies_in_its_cells() {
    let mut layer = Layer::default();
    // 8 x 8 picture pixels from (3, 2): device pixels 15 to 54 across and 10 to 49 down.
    let tile = picture(0, 8, 8);
    let clipped = |clip| Sprite {
        clip: Some(clip),
        ..sprite(0, &tile, 3, 2)
    };
    let part = |text: &str| format!("\x1b[{}", text.rsplit_once("\x1b[").unwrap().1);
    // Cells (2, 1) and (3, 1): device pixels 20 to 39 across and 20 to 39 down.
    let text = written(&mut layer, vec![clipped((2, 1, 2, 1))]);
    let want = format!("\x1b[2;3H\x1b_Ga=p,i={A},p=1,x=5,y=10,w=20,h=20,X=0,Y=0,z=1,C=1,q=2\x1b\\");
    assert_eq!(part(&text), want);
    // A clip that holds its first cells starts inside the cell, where the picture does.
    let text = written(&mut layer, vec![clipped((0, 0, 3, 9))]);
    let want = format!("\x1b[1;2H\x1b_Ga=p,i={A},p=1,x=0,y=0,w=15,h=40,X=5,Y=10,z=1,C=1,q=2\x1b\\");
    assert_eq!(text, want);
    // All of it inside the clip: it is whole.
    let text = written(&mut layer, vec![clipped((1, 0, 5, 3))]);
    assert_eq!(text, put(1, 2, A, 1, (5, 10)));
    // None of it: nothing is written for it, not even its picture.
    for clip in [(6, 0, 4, 9), (0, 3, 9, 4), (0, 0, 1, 9), (2, 1, 0, 1)] {
        let text = written(&mut Layer::default(), vec![clipped(clip)]);
        assert_eq!(text, "", "{clip:?}");
    }
    // And one that was shown goes when its clip leaves it nothing.
    assert_eq!(written(&mut layer, vec![clipped((6, 0, 4, 9))]), gone(A, 1));
}

#[test]
fn a_sprite_is_placed_at_its_own_height_in_the_stack() {
    let mut layer = Layer::default();
    let dot = picture(0, 1, 1);
    let at = |z| Sprite {
        z,
        ..sprite(0, &dot, 0, 0)
    };
    let text = written(&mut layer, vec![at(37)]);
    assert!(text.ends_with(",X=0,Y=0,z=37,C=1,q=2\x1b\\"), "{text:?}");
    assert_eq!(written(&mut layer, vec![at(37)]), "");
    let text = written(&mut layer, vec![at(-2)]);
    assert_eq!(
        text,
        format!("\x1b[1;1H\x1b_Ga=p,i={A},p=1,X=0,Y=0,z=-2,C=1,q=2\x1b\\")
    );
}

#[test]
fn an_image_nothing_shows_is_kept_for_a_while_and_then_deleted() {
    let mut layer = Layer::default();
    let (dot, other) = (picture(0, 1, 1), picture(1, 1, 1));
    written(&mut layer, vec![sprite(0, &dot, 0, 0)]);
    let swap = written(&mut layer, vec![sprite(0, &other, 0, 0)]);
    assert_eq!(
        swap,
        gone(A, 1) + &sent(B, &other) + &put(1, 1, B, 1, (0, 0))
    );
    for _ in 1..KEEP {
        assert_eq!(written(&mut layer, vec![sprite(0, &other, 0, 0)]), "");
    }
    let last = written(&mut layer, vec![sprite(0, &other, 0, 0)]);
    assert_eq!(last, format!("\x1b_Ga=d,d=I,i={A},q=2\x1b\\"));
    // Shown again after that, it is sent again.
    let text = written(&mut layer, vec![sprite(0, &dot, 0, 0)]);
    assert_eq!(text, gone(B, 1) + &one(A) + &put(1, 1, A, 1, (0, 0)));
    // A write without a new set is the same frame again, and ages nothing.
    let mut still = Layer::default();
    written(&mut still, vec![sprite(0, &dot, 0, 0)]);
    written(&mut still, Vec::new());
    for _ in 0..3 * KEEP {
        let mut out = Vec::new();
        still.write(CELL, &mut out);
        assert_eq!(out, b"");
    }
}

#[test]
fn cells_of_another_size_have_every_image_dropped_and_sent_for_them() {
    let mut layer = Layer::default();
    let dot = picture(0, 1, 1);
    let first = written(&mut layer, vec![sprite(0, &dot, 3, 0)]);
    let mut out = Vec::new();
    layer.write((8, 16), &mut out);
    let text = String::from_utf8(out).unwrap();
    let mut dropped = Vec::new();
    drop_all(&mut dropped);
    let rest = text.strip_prefix(std::str::from_utf8(&dropped).unwrap());
    let rest = rest.expect("the images of the old size are not dropped");
    assert!(
        rest.starts_with("\x1b_Ga=t,f=32,o=z,s=4,v=4,i=1667462912,"),
        "{rest:?}"
    );
    assert!(rest.ends_with("\x1b[1;2H\x1b_Ga=p,i=1667462912,p=1,X=4,Y=0,z=1,C=1,q=2\x1b\\"));
    assert_ne!(text, first);
    // The first write of all drops nothing: there is nothing of another size.
    assert!(first.starts_with("\x1b_Ga=t,"), "{first:?}");
}

#[test]
fn with_every_id_held_the_image_shown_longest_ago_gives_way() {
    let mut layer = Layer::default();
    let old = picture(255, 1, 2);
    written(&mut layer, vec![sprite(0, &old, 0, 0)]);
    let many: Vec<Arc<Picture>> = (0..=254).map(|shade| picture(shade, 1, 1)).collect();
    let all: Vec<Sprite> = (0..).zip(&many).map(|(n, p)| sprite(n, p, 0, 0)).collect();
    let text = written(&mut layer, all.clone());
    assert_eq!(text.matches("a=t,").count(), 255);
    assert!(!text.contains("d=I"), "256 images are held at once");
    // One more: the picture no sprite has shown since the first frame goes.
    let extra = picture(0, 2, 2);
    let mut more = all;
    more.push(sprite(999, &extra, 0, 0));
    let text = written(&mut layer, more);
    let want = format!("\x1b_Ga=d,d=I,i={A},q=2\x1b\\") + &sent(A, &extra);
    assert!(text.starts_with(&want), "{text:?}");
    assert_eq!(text.matches("a=t,").count(), 1);
}

#[test]
fn a_kept_picture_that_is_wanted_again_does_not_give_way_to_a_new_one() {
    let mut layer = Layer::default();
    let pictures: Vec<_> = (0..=255).map(|shade| picture(shade, 1, 1)).collect();
    written(&mut layer, vec![sprite(0, &pictures[0], 0, 0)]);
    let rest: Vec<Sprite> = (1..)
        .zip(&pictures[1..])
        .map(|(n, p)| sprite(n, p, 0, 0))
        .collect();
    written(&mut layer, rest);
    // Every id is held, and the first picture has gone unshown the longest. A new picture
    // that comes before it in the list takes another's id, so that it is placed, not sent.
    let new = picture(7, 2, 1);
    let text = written(
        &mut layer,
        vec![sprite(900, &new, 0, 0), sprite(0, &pictures[0], 2, 0)],
    );
    assert!(text.contains(&format!("a=d,d=I,i={B},q=2")), "{text}");
    assert!(!text.contains(&format!("a=d,d=I,i={A},q=2")), "{text}");
    assert!(text.contains(&format!("a=p,i={A},")), "{text}");
    assert_eq!(text.matches("a=t,").count(), 1);
}

#[test]
fn nothing_wanted_writes_nothing() {
    assert_eq!(written(&mut Layer::default(), Vec::new()), "");
}

#[test]
fn the_query_and_the_exit_commands_are_pinned() {
    assert_eq!(QUERY, b"\x1b_Gi=31,s=1,v=1,a=q,t=d,f=24;AAAA\x1b\\");
    let mut out = Vec::new();
    drop_all(&mut out);
    assert_eq!(out, b"\x1b_Ga=d,d=R,x=1667462912,y=1667463167,q=2\x1b\\");
}
