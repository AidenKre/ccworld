//! Tests for cutting a label's words into at most two lines.

use super::*;
use crate::ui::text::{SEP, cells};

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
fn the_longest_quiet_words_wrap_and_are_cut_as_other_figures_are() {
    let segs = label("frontend-api", "quiet 47h", "2 agents");
    let whole = "frontend-api quiet 47h · 2 agents".len();
    for limit in 4..=whole {
        let lines = wrap(&segs, limit, limit);
        let widths: Vec<usize> = lines.iter().map(|l| cells(l)).collect();
        assert!(widths.iter().all(|w| *w <= limit), "{limit}: {widths:?}");
        if limit >= "quiet 47h · 2 agents".len() {
            let said = text(&lines).join(" ");
            assert!(said.contains("quiet 47h"), "{limit}: {said}");
        }
    }
}

#[test]
fn a_label_that_fits_stays_whole_on_one_line() {
    let segs = label("api", "840/min", "2 agents");
    assert_eq!(wrap(&segs, 30, 30), vec![segs.clone()]);
    assert_eq!(wrap(&segs, 22, 22), vec![segs.clone()]);
    assert_eq!(text(&wrap(&segs, 21, 21)), ["api", "840/min · 2 agents"]);
    assert_eq!(
        wrap(&label("api", "", ""), 3, 3),
        vec![label("api", "", "")]
    );
}

#[test]
fn a_label_that_does_not_fit_breaks_between_the_name_and_the_figure() {
    let lines = wrap(&label("frontend", "blocked 5m", ""), 12, 12);
    assert_eq!(text(&lines), ["frontend", "blocked 5m"]);
    assert_eq!(lines[0][0].1, Tone::Bright);
    assert_eq!(lines[1][0].1, Tone::Alert, "the figure keeps its tone");
    let lines = wrap(&label("a", "b", "3 agents"), 5, 5);
    assert_eq!(text(&lines), ["a", "b · …"]);
}

#[test]
fn the_separator_is_dropped_when_the_agents_start_the_second_line() {
    let lines = wrap(&label("frontend-api", "", "2 agents"), 14, 14);
    assert_eq!(text(&lines), ["frontend-api", "2 agents"]);
    assert_eq!(lines[1][0].1, Tone::Text);
}

#[test]
fn a_second_line_that_does_not_fit_is_cut_with_an_ellipsis() {
    let lines = wrap(&label("api", "permission 12m", "12 agents"), 12, 12);
    assert_eq!(text(&lines), ["api", "permission …"]);
    assert_eq!(wrap(&label("api", "done 5m", ""), 4, 4).len(), 2);
    assert_eq!(text(&wrap(&label("api", "done 5m", ""), 4, 4))[1], "don…");
}

#[test]
fn the_second_line_may_be_wider_than_the_first_so_a_state_is_never_cut_for_a_slot() {
    let lines = wrap(&label("project-1", "permission 2m", ""), 9, 18);
    assert_eq!(text(&lines), ["project-1", "permission 2m"]);
    let lines = wrap(&label("project-1", "question 30s", "2 agents"), 9, 18);
    assert_eq!(text(&lines), ["project-1", "question 30s · 2 …"]);
}

#[test]
fn every_state_word_is_whole_at_both_widths_whatever_the_name() {
    let names = [
        "a",
        "api",
        "project-12",
        &"n".repeat(40),
        "漢字漢字漢字漢字漢字",
    ];
    let figures = [
        "840/min",
        "1.4k/min",
        "14k/min",
        "done 3m",
        "error",
        "limit",
        "question 30s",
        "permission 2m",
        "plan 5s",
        "permission 12m",
    ];
    for name in names {
        for figure in figures {
            for first in [9, 18] {
                let lines = wrap(&label(name, figure, "3 agents"), first, 18);
                let line = lines.last().map(|l| text(std::slice::from_ref(l)).concat());
                let word = figure.split(' ').next().unwrap_or_default();
                assert!(
                    line.is_some_and(|l| l.contains(word)),
                    "{name:?} {figure:?} at {first}: {lines:?}"
                );
            }
        }
    }
}

#[test]
fn a_name_that_does_not_fit_is_cut_and_its_figure_goes_below() {
    let lines = wrap(&label("ccworld-frontend-redesign", "840/min", ""), 9, 18);
    assert_eq!(text(&lines), ["ccworld-…", "840/min"]);
    let lines = wrap(&label("my long project", "840/min", ""), 9, 18);
    assert_eq!(text(&lines), ["my long …", "840/min"]);
    let lines = wrap(&label("ccworld-frontend-redesign", "", ""), 9, 18);
    assert_eq!(
        text(&lines),
        ["ccworld-…"],
        "a name alone has no second line"
    );
    let lines = wrap(&label("ccworld-frontend-redesign", "840/min", ""), 1, 1);
    assert_eq!(text(&lines), ["…", "…"]);
}

#[test]
fn no_room_or_no_words_gives_no_lines() {
    assert_eq!(
        wrap(&label("api", "840/min", ""), 0, 0),
        Vec::<Vec<Seg>>::new()
    );
    assert_eq!(wrap(&[], 10, 10), Vec::<Vec<Seg>>::new());
}

#[test]
fn a_wide_char_is_counted_as_two_cells_and_never_split() {
    let lines = wrap(&label("漢字漢字漢", "ok", ""), 8, 8);
    assert_eq!(text(&lines), ["漢字漢…", "ok"]);
    let lines = wrap(&label("漢字漢字漢字漢字漢字", "permission 2m", ""), 9, 18);
    assert_eq!(text(&lines), ["漢字漢字…", "permission 2m"]);
    assert_eq!(text(&wrap(&label("漢字", "ok", ""), 6, 6)), ["漢字", "ok"]);
    assert_eq!(wrap(&label("漢字", "ok", ""), 7, 7).len(), 1);
}
