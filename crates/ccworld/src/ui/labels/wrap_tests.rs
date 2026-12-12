//! Tests for cutting a label's words into at most two lines.

use super::*;
use crate::ui::text::SEP;

fn label(name: &str, figure: &str, agents: &str) -> Vec<Seg> {
    let mut segs = vec![(name.to_string(), Tone::Bright)];
    if !figure.is_empty() {
        segs.push((format!(" {figure}"), Tone::Alert));
    }
    if !agents.is_empty() {
        segs.push((SEP.to_string(), Tone::Dim));
        segs.push((agents.to_string(), Tone::Text));
    }
    segs
}

/// The lines as plain text.
fn text(lines: &[Vec<Seg>]) -> Vec<String> {
    lines
        .iter()
        .map(|l| l.iter().map(|(t, _)| t.as_str()).collect())
        .collect()
}

#[test]
fn a_label_that_fits_stays_whole_on_one_line() {
    let segs = label("api", "840/min", "2 agents");
    assert_eq!(wrap(&segs, 30), vec![segs.clone()]);
    assert_eq!(wrap(&segs, 22), vec![segs.clone()]);
    assert_eq!(text(&wrap(&segs, 21)), ["api", "840/min · 2 agents"]);
    assert_eq!(wrap(&label("api", "", ""), 3), vec![label("api", "", "")]);
}

#[test]
fn a_label_that_does_not_fit_breaks_between_the_name_and_the_figure() {
    let lines = wrap(&label("frontend", "blocked 5m", ""), 12);
    assert_eq!(text(&lines), ["frontend", "blocked 5m"]);
    assert_eq!(lines[0][0].1, Tone::Bright);
    assert_eq!(lines[1][0].1, Tone::Alert, "the figure keeps its tone");
    let lines = wrap(&label("a", "b", "3 agents"), 5);
    assert_eq!(text(&lines), ["a", "b · …"]);
}

#[test]
fn the_separator_is_dropped_when_the_agents_start_the_second_line() {
    let lines = wrap(&label("frontend-api", "", "2 agents"), 14);
    assert_eq!(text(&lines), ["frontend-api", "2 agents"]);
    assert_eq!(lines[1][0].1, Tone::Text);
}

#[test]
fn a_second_line_that_does_not_fit_is_cut_with_an_ellipsis() {
    let lines = wrap(&label("api", "permission 12m", "12 agents"), 12);
    assert_eq!(text(&lines), ["api", "permission …"]);
    assert_eq!(wrap(&label("api", "done 5m", ""), 4).len(), 2);
    assert_eq!(text(&wrap(&label("api", "done 5m", ""), 4))[1], "don…");
}

#[test]
fn a_name_of_several_words_breaks_at_the_last_space_that_fits() {
    let lines = wrap(&label("my long project", "840/min", ""), 9);
    assert_eq!(text(&lines), ["my long", "project …"]);
    assert_eq!(lines[0][0].1, Tone::Bright);
    let lines = wrap(&label("my long project", "", ""), 9);
    assert_eq!(text(&lines), ["my long", "project"]);
    let lines = wrap(&label("a very long name", "x", ""), 8);
    assert_eq!(text(&lines), ["a very", "long na…"]);
}

#[test]
fn a_name_of_one_long_word_is_cut_and_its_figure_goes_below() {
    let lines = wrap(&label("ccworld-frontend-redesign", "840/min", ""), 9);
    assert_eq!(text(&lines), ["ccworld-…", "840/min"]);
    let lines = wrap(&label("ccworld-frontend-redesign", "", ""), 9);
    assert_eq!(
        text(&lines),
        ["ccworld-…"],
        "a name alone has no second line"
    );
    let lines = wrap(&label("ccworld-frontend-redesign", "840/min", ""), 1);
    assert_eq!(text(&lines), ["…", "…"]);
}

#[test]
fn no_room_or_no_words_gives_no_lines() {
    assert_eq!(
        wrap(&label("api", "840/min", ""), 0),
        Vec::<Vec<Seg>>::new()
    );
    assert_eq!(wrap(&[], 10), Vec::<Vec<Seg>>::new());
}

#[test]
fn a_wide_char_is_counted_as_two_cells_and_never_split() {
    let lines = wrap(&label("漢字漢字漢", "ok", ""), 8);
    assert_eq!(text(&lines), ["漢字漢…", "ok"]);
    let lines = wrap(&label("漢字", "ok", ""), 6);
    assert_eq!(text(&lines), ["漢字", "ok"]);
    assert_eq!(wrap(&label("漢字", "ok", ""), 7).len(), 1);
}
