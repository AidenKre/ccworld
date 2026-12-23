use super::*;

/// The image id of key 0 and 1.
const A: u32 = 1_667_462_912;
const B: u32 = A + 1;

fn picture(key: u8, width: u16, height: u16) -> Arc<Picture> {
    let n = usize::from(width) * usize::from(height) * 4;
    Arc::new(Picture {
        key,
        width,
        height,
        rgba: vec![0; n],
    })
}

fn sprite(key: u32, picture: &Arc<Picture>, x: i32, y: i32) -> Sprite {
    Sprite {
        key: (7, key),
        picture: Arc::clone(picture),
        x,
        y,
    }
}

fn written(layer: &mut Layer, sprites: Vec<Sprite>) -> String {
    let mut out = Vec::new();
    layer.set(sprites);
    layer.write((10, 20), &mut out);
    String::from_utf8(out).unwrap()
}

/// The upload of a 1 x 1 clear picture as image `id`.
fn one(id: u32) -> String {
    format!("\x1b_Ga=t,f=32,s=1,v=1,i={id},q=2,m=0;AAAAAA==\x1b\\")
}

fn put(row: u32, col: u32, id: u32, p: u32, offset: (u32, u32)) -> String {
    let (x, y) = offset;
    format!("\x1b[{row};{col}H\x1b_Ga=p,i={id},p={p},X={x},Y={y},z=1,C=1,q=2\x1b\\")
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
fn an_upload_is_cut_into_chunks_of_4096() {
    let mut layer = Layer::default();
    // 32 x 49 x 4 = 6272 bytes, 8364 in base64: 4096, 4096 and 172.
    let big = picture(0, 32, 49);
    let text = written(&mut layer, vec![sprite(0, &big, 0, 0)]);
    let data = base64(&big.rgba);
    assert_eq!(data.len(), 8364);
    let parts: Vec<&str> = data
        .as_bytes()
        .chunks(4096)
        .map(|c| std::str::from_utf8(c).unwrap())
        .collect();
    let want = format!(
        "\x1b_Ga=t,f=32,s=32,v=49,i={A},q=2,m=1;{}\x1b\\\x1b_Gm=1;{}\x1b\\\x1b_Gm=0;{}\x1b\\{}",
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
    let text = written(
        &mut layer,
        vec![sprite(0, &dot, 23, 45), sprite(1, &dot, 0, 19)],
    );
    let want = one(A) + &put(3, 3, A, 1, (3, 5)) + &put(1, 1, A, 2, (0, 19));
    assert_eq!(text, want);
}

#[test]
fn a_sprite_is_written_only_when_it_moves_or_changes_and_removed_when_gone() {
    let mut layer = Layer::default();
    let (dot, other) = (picture(0, 1, 1), picture(1, 1, 1));
    written(
        &mut layer,
        vec![sprite(0, &dot, 0, 0), sprite(1, &dot, 40, 0)],
    );
    let stand = vec![sprite(0, &dot, 0, 0), sprite(1, &dot, 40, 0)];
    assert_eq!(written(&mut layer, stand), "");
    let moved = vec![sprite(0, &dot, 0, 0), sprite(1, &dot, 41, 0)];
    assert_eq!(written(&mut layer, moved), put(1, 5, A, 2, (1, 0)));
    // Another image under the same key: the old placement goes first.
    let turned = vec![sprite(0, &dot, 0, 0), sprite(1, &other, 41, 0)];
    let want = format!("\x1b_Ga=d,d=i,i={A},p=2,q=2\x1b\\") + &one(B) + &put(1, 5, B, 2, (1, 0));
    assert_eq!(written(&mut layer, turned), want);
    let fewer = vec![sprite(1, &other, 41, 0)];
    let want = format!("\x1b_Ga=d,d=i,i={A},p=1,q=2\x1b\\");
    assert_eq!(written(&mut layer, fewer), want);
    // The freed id goes to the next newcomer.
    let more = vec![sprite(1, &other, 41, 0), sprite(2, &dot, 0, 0)];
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
    let want = format!("\x1b_Ga=t,f=32,s=2,v=1,i={A},q=2,m=0;AAAAAAAAAAA=\x1b\\");
    assert_eq!(text, want + &put(1, 1, A, 1, (0, 0)));
}

#[test]
fn a_picture_past_the_left_or_top_edge_is_cut() {
    let mut layer = Layer::default();
    let tile = picture(0, 4, 3);
    let text = written(&mut layer, vec![sprite(0, &tile, -1, -2)]);
    let want = format!("\x1b[1;1H\x1b_Ga=p,i={A},p=1,x=1,y=2,w=3,h=1,X=0,Y=0,z=1,C=1,q=2\x1b\\");
    assert!(text.ends_with(&want), "{text:?}");
    let mut layer = Layer::default();
    for (x, y) in [(-4, 0), (0, -3)] {
        assert_eq!(written(&mut layer, vec![sprite(0, &tile, x, y)]), "");
    }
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
