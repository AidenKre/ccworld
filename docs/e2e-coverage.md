# What a person can see or do, and what covers it

One row per visible thing or action. `R` is the rule in the build spec (`ADR19` is the settings
file, ADR 0019; `-` has no rule). Paths: `src/` is `crates/ccworld/src/`, `tests/` is
`crates/ccworld/tests/`, `term/` is `crates/term/src/`. `GAP` means no test or run covers the row
today; where only one half is covered, the cell says `GAP` first and names the half.
Kinds: scenario (a story in `tests/scenarios.rs`), unit (a module test), animation (a time-series
test of the art), pty (`scripts/e2e-pty.py`, `scripts/e2e_pty_cases.py`), real-session (`scripts/live-kitty.sh`, by hand),
generator (`make gallery` frames).

Failure output of the scenario helpers is short: a summary line with the tick, at most ten
`row N want: ... / got: ...` lines, and the whole screen only with `E2E_VERBOSE=1`.

## Fleet keys

| Area | Row | R | Covered by | Kind |
|---|---|---|---|---|
| Fleet keys | h j k l and the arrows name four directions | R40 | src/app/state/tests.rs::map_keys_and_arrows_name_the_four_directions | unit |
| Fleet keys | j/k/h/l move to the nearest ship drawn that way | R40 | src/app/state/tests.rs::j_k_and_arrows_move_by_drawn_position | unit |
| Fleet keys | the nearest ship that way, within 45 degrees first, and ties | R40 | src/ui/select.rs::nearest_from_centre_in_each_direction, nearest_measures_the_way_along_plus_the_way_across, nearest_ties_go_to_the_ship_less_off_the_line_then_by_index; src/ui/select/grid/tests.rs::every_key_goes_the_way_it_points_or_comes_round_from_the_far_edge, a_key_takes_the_nearest_ship_that_lies_more_that_way_than_sideways, every_ship_is_reachable_from_every_start_the_lighthouse_included | unit |
| Fleet keys | a ship counts as that way up to three times as far across as along, else the key comes round; a wide window keeps every ship reachable | R40, ADR95 | src/ui/select/grid/tests/reach.rs::a_ship_off_the_line_is_taken_up_to_three_times_as_far_across_as_along, k_on_the_north_anchored_ship_of_a_wide_window_comes_round_to_the_one_below, every_ship_of_a_wide_window_is_reachable_from_every_start | unit |
| Fleet keys | exact landing from the top-left and bottom-right corners | R40, ADR95 | src/ui/select/grid/tests/reach.rs::the_top_left_and_bottom_right_corners_lead_to_the_far_ends_of_their_row_and_column | unit |
| Fleet keys | a key pressed while a ship is mid-sail goes by where it is drawn | R40, ADR95 | src/ui/compose/tests/sailing.rs::a_walk_key_pressed_while_a_ship_is_under_way_goes_to_where_it_is_seen | unit |
| Fleet keys | each press goes only by where the ships are drawn: no way back, after any run of keys or a resize | R40, ADR95 | src/ui/select/grid/tests/column.rs::h_straight_after_l_goes_by_the_picture_not_back_to_the_ship_l_left, k_straight_after_j_goes_to_the_ship_above_not_back_to_the_ship_j_left, every_press_of_a_run_is_the_press_a_fresh_selection_would_make, after_a_resize_the_next_key_goes_by_the_new_picture; src/app/state/tests/walk.rs::each_key_goes_by_where_the_ships_are_drawn_whatever_was_pressed_before; src/app/state/tests.rs::j_straight_after_k_moves_as_it_does_after_any_other_key | unit |
| Fleet keys | coming round at each edge | R40 | src/ui/select.rs::nearest_goes_round_from_an_edge_to_the_same_row_or_column | unit |
| Fleet keys | one ship only: a key changes nothing | R40 | src/ui/select.rs::nearest_single_point_or_bad_index_is_none | unit |
| Fleet keys | empty fleet: keys do nothing, panel says so | R40 | src/ui/select.rs::ensure_falls_back_to_first_then_clears; src/ui/hud/tests.rs::no_selection_shows_the_empty_fleet_text | unit |
| Fleet keys | selection moves when its ship vanishes | R40 | src/ui/select.rs::ensure_moves_to_queue_head_when_id_vanished | unit |
| Fleet keys | the arrows walk as h j k l, and each direction key goes to a named ship, wrapping | R40 | tests/scenarios/keys.rs::the_arrows_walk_as_h_j_k_and_l_do, each_direction_key_goes_to_the_nearest_ship_drawn_that_way_and_wraps | scenario |
| Fleet keys | one ship or none: direction keys change nothing | R40 | tests/scenarios/keys.rs::with_one_ship_every_direction_key_keeps_it_selected, with_no_ship_the_arrows_do_nothing | scenario |
| Fleet keys | arrow keys through a real terminal | R40 | scripts/e2e_pty_cases.py::case_arrows (CSI and SS3 forms follow the h j k l walk of four sessions); scripts/e2e-pty.py::case_navigation | pty |
| Fleet keys | Tab walks the attention queue (Blocked, Error, Done, oldest first) | R41 | src/app/state/tests.rs::tab_and_back_tab_walk_the_attention_queue; src/ui/select.rs::queue_orders_blocked_error_done_oldest_first | unit |
| Fleet keys | Shift-Tab walks it backwards | R41 | src/ui/select.rs::step_queue_cycles_and_wraps, step_queue_enters_at_head_or_tail_from_outside | unit |
| Fleet keys | Tab with an empty queue changes nothing | R41 | src/ui/select.rs::step_queue_with_an_empty_queue_changes_nothing | unit |
| Fleet keys | Tab in a story with several ships | R41 | tests/scenarios/screens.rs::tab_and_back_tab_walk_the_waiting_ships_oldest_first | scenario |
| Fleet keys | Tab through a real terminal | R41 | scripts/e2e-pty.py::case_tab | pty |
| Fleet keys | Enter asks for a switch and visits a Done ship on success | R42 | src/app/state/tests.rs::enter_asks_for_a_switch_and_visits_only_when_it_succeeds | unit |
| Fleet keys | Enter anchors a Done ship end to end | R16, R42 | tests/scenarios.rs::without_hooks_the_session_file_drives_the_ship_and_a_visit_anchors_it | scenario |
| Fleet keys | Enter switch error flashes for five seconds | R42 | src/app/state/tests.rs::a_failed_switch_flashes_for_five_seconds_and_visits_nothing | unit |
| Fleet keys | Enter switch error flashes end to end and visits nothing | R42 | tests/scenarios/keys.rs::a_switch_that_fails_flashes_its_reason_for_five_seconds_and_visits_nothing | scenario |
| Fleet keys | Enter with nothing selected | R42 | src/app/state/tests.rs::enter_with_nothing_selected_switches_nothing | unit |
| Fleet keys | Enter switches a real kitty window | R42 | scripts/live-kitty.sh | real-session |
| Fleet keys | L selects the lighthouse, L again goes back, Enter there opens the keeper, a walk key never lands on it, a walk key from it goes to the ship that way as seen from it, L again goes back to the ship that was selected, and o changes nothing: not the screen, the selection or the keeper | ADR64, ADR86 | src/app/state/tests/keeper.rs::shift_l_selects_the_lighthouse_and_starts_nothing_and_enter_after_it_starts_one_attempt, o_does_nothing_and_a_walk_key_leaves_the_lighthouse_for_the_ship_that_way; src/app/run/tests/keeper.rs::o_leaves_the_screen_the_selection_and_the_keeper_as_they_were; src/ui/select/lighthouse/tests.rs::no_walk_key_ever_lands_on_the_lighthouse_over_fleets_of_one_to_twelve_ships, from_the_lighthouse_a_key_goes_to_the_ship_that_way_from_the_lamp, l_again_goes_back_to_the_ship_that_was_selected, the_next_walk_key_moves_from_the_ship_the_lamp_gave; src/app/state/tests/walk.rs::off_the_lighthouse_each_key_goes_that_way_and_l_goes_back_to_the_ship_that_was; tests/scenarios/keys.rs::shift_l_selects_the_lighthouse_and_a_walk_key_or_l_leaves_it | unit |
| Fleet keys | s opens settings | ADR19 | src/app/run/tests/settings.rs::s_opens_the_screen_and_esc_closes_it_to_the_frame_without_it | unit |
| Fleet keys | r starts a rename | R43 | src/app/state/tests.rs::rename_saves_to_disk_then_shows_the_name | unit |
| Fleet keys | q quits from the fleet, screen restored | R60 | tests/scenarios.rs::q_quits_and_the_last_bytes_leave_the_alternate_screen | scenario |
| Fleet keys | q quits through a real terminal | R60 | scripts/e2e-pty.py::case_quit_keys | pty |
| Fleet keys | Ctrl-C quits from the fleet | R60 | src/app/state/tests.rs::q_and_ctrl_c_quit_outside_the_editor | unit |
| Fleet keys | q and Ctrl-C quit from the fleet and from a window too small, screen restored | R60 | tests/scenarios/keys.rs::q_and_ctrl_c_quit_from_the_fleet_and_from_a_window_too_small | scenario |
| Fleet keys | q closes the settings screen without quitting | ADR19 | tests/scenarios/keys.rs::q_in_the_settings_screen_closes_it_without_quitting | scenario |
| Fleet keys | rename: q is a letter, Esc and Ctrl-C cancel, a second Ctrl-C quits | R43 | tests/scenarios/keys.rs::rename_takes_q_as_a_letter_and_esc_and_ctrl_c_cancel_before_a_second_ctrl_c_quits | scenario |
| Fleet keys | Ctrl-C quits through a real terminal | R60 | scripts/e2e_pty_cases.py::case_ctrl_c (first Ctrl-C cancels an open rename unsaved, the second ends); scripts/e2e-pty.py::case_quit_keys | pty |
| Fleet keys | q or Ctrl-C from the settings screen | ADR19 | src/app/run/tests/settings.rs::with_the_screen_open_keys_reach_only_the_screen_and_ctrl_c_quits; src/ui/settings/tests.rs::esc_s_and_q_close_and_other_keys_do_nothing | unit |
| Fleet keys | Ctrl-C quits from the settings screen | ADR19, R60 | tests/scenarios/keys.rs::ctrl_c_in_the_settings_screen_quits_and_gives_the_terminal_back | scenario |
| Fleet keys | q is typed and Ctrl-C cancels inside rename | R43 | src/app/state/tests.rs::q_is_typed_and_ctrl_c_cancels_while_renaming | unit |
| Fleet keys | s is a letter inside rename | R43 | src/app/run/tests/settings.rs::s_is_a_letter_in_the_rename_editor | unit |
| Fleet keys | keys while the window is too small | R30 | tests/scenarios/terminal.rs::keys_in_a_window_too_small_are_harmless_and_work_after_it_grows | scenario |
| Fleet keys | in a window too small the map ignores every key but q and Ctrl-C; `s` opens no settings and saves nothing | R30 | src/app/state/tests/hidden.rs::in_a_window_too_small_the_map_ignores_every_key_but_q_and_ctrl_c, s_in_a_window_too_small_opens_nothing_and_a_later_key_saves_no_setting; src/app/run/tests/settings.rs::s_in_a_window_too_small_opens_no_screen_and_saves_nothing_when_the_window_grows | unit |
| Rename | a rename editor in a window too small gets no key, saves nothing and keeps its text; q and Ctrl-C quit | R30, R43 | src/app/state/tests/hidden.rs::a_hidden_rename_editor_takes_no_key_saves_nothing_and_keeps_its_text, q_and_ctrl_c_quit_from_a_window_too_small_with_or_without_the_editor, ctrl_c_cancels_the_editor_when_seen_and_a_second_one_quits | unit |
| Rename | a paste in a window too small is not inserted; a later one is | R30, R43 | src/app/state/tests/hidden.rs::a_paste_in_a_window_too_small_does_not_reach_the_editor_but_a_later_one_does | unit |
| Fleet keys | too small through a real terminal: only the size message, s r Tab h j k l Enter ignored, q quits, growing back shows the same selection | R30 | scripts/e2e_pty_cases.py::case_small_map | pty |
| Settings | settings open in a window too small through a real terminal: keys ignored, unchanged and still open when it grows, Ctrl-C quits | R30 | scripts/e2e_pty_cases.py::case_small_settings | pty |
| Rename | the editor with typed text in a window too small through a real terminal: keys and a paste ignored, the text is still there when it grows, q quits | R30, R43 | scripts/e2e_pty_cases.py::case_small_rename | pty |
| Rename | a paste through a real terminal is inserted without its newline, ends at 40 characters and is saved only by Enter | R44, R43 | scripts/e2e_pty_cases.py::case_paste_in_the_editor | pty |
| Fleet keys | a paste through a real terminal on the map changes nothing and does not quit | R44 | scripts/e2e_pty_cases.py::case_paste_on_the_map | pty |
| Fleet keys | a late switch answer for an unasked pid | R42 | src/app/state/tests.rs::a_late_answer_for_an_unasked_pid_visits_nothing | unit |

## Settings

| Area | Row | R | Covered by | Kind |
|---|---|---|---|---|
| Settings | screen opens, shows its box and rows | ADR19 | src/ui/settings/tests.rs::the_box_is_centred_with_its_rows_readable | unit |
| Settings | the selected row is marked | ADR19 | src/ui/settings/tests.rs::the_selected_row_is_marked_bold_and_values_are_alert | unit |
| Settings | j and k wrap between the rows | ADR19 | src/ui/settings/tests.rs::k_from_the_first_row_wraps_to_the_last_and_j_wraps_back; tests/scenarios/settings.rs::the_settings_keys_wrap_and_every_close_key_closes | unit, scenario |
| Settings | sea-ice limit: l forward, h backward | ADR19 | src/ui/settings/tests.rs::l_cycles_sea_ice_forward_and_h_backward | unit |
| Settings | Enter, space and the arrows act like l and h | ADR19 | src/ui/settings/tests.rs::enter_space_right_and_left_act_like_l_and_h | unit |
| Settings | notifications toggle leaves sea ice alone | ADR19 | src/ui/settings/tests.rs::notifications_toggle_and_leave_sea_ice_alone | unit |
| Settings | Esc, s and q close it | ADR19 | src/ui/settings/tests.rs::esc_s_and_q_close_and_other_keys_do_nothing; tests/scenarios/settings.rs::the_settings_keys_wrap_and_every_close_key_closes | unit, scenario |
| Settings | closing returns to the fleet frame | ADR19 | src/app/run/tests/settings.rs::s_opens_the_screen_and_esc_closes_it_to_the_frame_without_it | unit |
| Settings | a change is saved before the next tick | ADR19 | src/app/run/tests/settings.rs::a_change_is_in_the_file_before_the_next_tick_returns | unit |
| Settings | a change keeps the file's order and other keys | ADR19 | src/prefs/tests.rs::set_keeps_order_and_unknown_keys | unit |
| Settings | kept after a restart | ADR19 | tests/scenarios/screens.rs::a_changed_setting_is_saved_and_kept_after_a_restart | scenario |
| Settings | save failure flashes and the value holds for the run | ADR19 | src/app/run/tests/settings.rs::a_failed_save_flashes_and_the_value_stays_for_this_run; tests/scenarios/settings.rs::a_setting_that_cannot_be_saved_applies_and_flashes | unit, scenario |
| Settings | a damaged file shows its problem and refuses writes | ADR19 | src/ui/settings/tests.rs::a_problem_shows_in_danger_under_the_file_line_and_none_leaves_it_blank; src/prefs/tests.rs::a_file_that_is_not_json_refuses_writes | unit |
| Settings | hand edits picked up on the five second check | ADR19 | src/app/run/tests/settings.rs::a_hand_edit_is_picked_up_on_the_five_second_check_and_shown; tests/scenarios/settings.rs::a_hand_edit_of_the_settings_file_reaches_the_open_screen | unit, scenario |
| Settings | the file path under the home shows a tilde, long ones are cut | ADR19 | src/app/run/tests/settings.rs::the_path_under_the_home_directory_is_shown_with_a_tilde; src/ui/settings/tests.rs::a_long_path_is_cut_from_the_left | unit |
| Settings | the hint beside a value, cut to the box | ADR19 | src/ui/settings/tests.rs::a_hint_sits_beside_its_value_in_quiet, a_hint_too_long_for_the_box_is_cut_inside_it | unit |
| Settings | the five-hour hint needs known usage | ADR19 | src/app/run/tests/settings.rs::the_five_hour_hint_needs_known_usage_without_that_window | unit |
| Settings | choosing the seven-day limit moves the ice | ADR19 | src/app/run/tests/settings.rs::choosing_the_seven_day_limit_changes_the_next_frames_ice | unit |
| Settings | the ice start row sits under the sea-ice row, steps by 5 from 0 to 95 and wraps; a value between steps moves to the next step pressed | ADR85 | src/ui/settings/tests/ice_start.rs::l_steps_up_by_five_and_wraps_from_95_to_0, h_steps_down_by_five_and_wraps_from_0_to_95, a_start_between_steps_moves_to_the_next_step_pressed | unit |
| Settings | a new ice start moves the next frame's ice and is kept after a restart | ADR85 | src/app/run/tests/settings/ice_start.rs::a_new_start_shows_on_the_next_frame_and_is_kept_across_a_restart; tests/scenarios/screens.rs::a_changed_setting_is_saved_and_kept_after_a_restart | unit, scenario |
| Settings | notifications off: held and later notices are dropped | ADR19 | src/app/run/tests/settings.rs::turning_notifications_off_drops_the_notices_being_held, a_notice_decided_while_off_is_never_sent_later | unit |
| Settings | focus polling is unchanged with notifications off | ADR19 | src/app/run/tests/settings.rs::done_ship_focus_polling_is_the_same_with_notifications_off | unit |
| Settings | window too small for the box | R30 | src/ui/settings/tests.rs::a_frame_too_small_for_the_box_is_left_untouched; src/app/run/tests/settings.rs::a_window_too_small_for_the_picture_shows_only_the_size_message_with_settings_open, a_hidden_settings_screen_gets_no_keys_and_is_still_open_when_the_window_grows, q_and_ctrl_c_quit_from_a_hidden_settings_screen | unit |
| Settings | screen gallery story | ADR19 | src/gallery/settings.rs::the_frames_open_change_and_close_cleanly | generator |
| Settings | screen at 272x80 | ADR19 | tests/scenarios/terminal.rs::the_settings_screen_opens_and_closes_in_a_272_by_80_window | scenario |

## Rename

| Area | Row | R | Covered by | Kind |
|---|---|---|---|---|
| Rename | typing appends to the name | R43 | src/ui/rename.rs::typing_appends_to_the_current_name | unit |
| Rename | the name is capped at 40 characters | R21 | src/ui/rename.rs::the_41st_char_is_ignored_and_the_40th_kept, a_long_current_name_is_capped_on_entry | unit |
| Rename | control characters are ignored | R22 | src/ui/rename.rs::control_chars_are_ignored | unit |
| Rename | Backspace, also on an empty buffer | R43 | src/ui/rename.rs::backspace_removes_the_last_char_and_is_safe_when_empty | unit |
| Rename | wide names keep their pairs in the panel | R22 | src/ui/hud/tests.rs::wide_chars_in_the_rename_buffer_keep_their_pairs, a_wide_rename_tail_keeps_its_pairs | unit |
| Rename | a name longer than the row shows its tail and cursor | R43 | src/ui/hud/tests.rs::a_rename_buffer_longer_than_the_row_shows_its_tail_and_cursor | unit |
| Rename | wide and non-ASCII names typed through the app | R22 | tests/scenarios/screens.rs::a_wide_non_ascii_rename_is_shown_and_kept_after_a_restart | scenario |
| Rename | the panel shows the buffer and the hint | R43 | src/ui/hud/tests.rs::rename_shows_the_buffer_and_the_hint; src/gallery/hud/tests.rs::the_rename_frames_end_with_the_new_name | unit |
| Rename | Enter saves, trimmed, to disk and screen | R43 | src/ui/rename.rs::enter_saves_trimmed_and_empty_clears; src/app/state/tests.rs::rename_saves_to_disk_then_shows_the_name | unit |
| Rename | an empty name clears the rename | R43 | src/app/state/tests.rs::clearing_a_rename_removes_it_from_disk_and_screen | unit |
| Rename | Enter with the name untouched does nothing | R43 | src/app/state/tests.rs::enter_on_an_unchanged_rename_cancels_and_pins_nothing | unit |
| Rename | Esc cancels and writes nothing | R43 | src/app/state/tests.rs::escape_closes_the_editor_and_writes_nothing | unit |
| Rename | Ctrl-C cancels | R43 | src/ui/rename.rs::esc_and_ctrl_c_cancel_other_keys_do_nothing | unit |
| Rename | a failed save flashes and keeps the old name | R43 | src/app/state/tests.rs::a_failed_save_flashes_and_keeps_the_old_name | unit |
| Rename | kept after a restart | R21 | tests/scenarios/screens.rs::a_wide_non_ascii_rename_is_shown_and_kept_after_a_restart, an_untouched_enter_esc_and_ctrl_c_leave_the_name_alone | scenario |
| Rename | a rename follows /clear | R21 | src/model/fleet/tests.rs::clear_carries_a_rename_to_the_new_id; src/app/run/tests/keep.rs::a_clear_carry_is_written_to_the_names_file | unit |
| Rename | rename beats the Claude name and the folder name | R21 | src/model/names/tests.rs::custom_wins_over_everything | unit |
| Rename | two instances keep each other's renames | R21 | src/names_file/tests.rs::two_instances_keep_each_others_renames | unit |
| Rename | rename of a session that ends mid-edit | R43 | tests/scenarios/screens.rs::a_session_that_ends_mid_rename_closes_the_editor_and_saves_nothing | scenario |

## Session states

| Area | Row | R | Covered by | Kind |
|---|---|---|---|---|
| Session states | no sessions: bars and empty panel | R36, R37 | src/ui/hud/tests.rs::no_selection_shows_the_empty_fleet_text; src/ui/text/tests.rs::top_bar_missing_usage | unit |
| Session states | no sessions in a story | R36 | tests/scenarios/states.rs::an_empty_fleet_says_so_in_the_bar_and_the_panel | scenario |
| Session states | one session: ship, label, bar, panel | R31, R34, R36, R37 | tests/scenarios.rs::without_hooks_the_session_file_drives_the_ship_and_a_visit_anchors_it | scenario |
| Session states | more than fit: the cap of twelve, `+N hidden`, zone berths | R31, R35 | src/model/cap/tests.rs::eight_blocked_and_twelve_working_draw_twelve_and_hide_eight_working; src/model/fleet/tests_view.rs::the_cap_hides_the_longest_idle_anchored_ships_but_keeps_them_in_the_view; src/ui/ships/tests.rs::a_full_pier_and_anchorage_leave_the_next_ship_out_and_indices_stay_right; tests/hud_rows/cap.rs::twenty_sessions_draw_twelve_and_count_eight_hidden | unit |
| Session states | more than fit: seen on screen | R35 | tests/scenarios/states.rs::more_sessions_than_fit_show_a_cap_and_count_the_hidden_ships | scenario |
| Session states | many sessions leave memory flat | R60 | tests/soak.rs::a_thousand_sessions_leave_every_structure_sized_by_the_live_ones | scenario |
| Session states | idle: working then 5 s idle anchors | R15 | tests/scenarios.rs::with_hooks_an_idle_file_and_no_event_for_5_s_anchors_the_ship | scenario |
| Session states | working: sails, wake, `N/min` label | R32, R34 | src/ui/ships/tests.rs::working_sets_sails_with_a_wake; src/ui/text/tests.rs::working_label_shows_speed | unit |
| Session states | working: panel lines one and two | R37 | src/ui/text/tests.rs::line_one_other_states, line_two_joins_known_parts | unit |
| Session states | working through a story | R12, R34, R36 | tests/scenarios.rs::a_working_session_shows_as_working_on_every_view | scenario |
| Session states | blocked on permission: label, pier, flag, panel, notice | R12, R32, R34, R37 | tests/scenarios.rs::a_permission_prompt_is_labelled_at_once_and_its_notice_hides_the_command | scenario |
| Session states | blocked on question: label, bar count, notice, cleared by answer | R12, R34, R36 | tests/scenarios.rs::a_question_is_shown_counted_and_notified_once_until_answered | scenario |
| Session states | blocked on plan: label and panel | R12, R34, R37 | src/ui/text/tests.rs::blocked_labels_name_reason_and_wait, line_one_permission_and_question | unit |
| Session states | blocked on plan in a story | R12 | tests/scenarios/states.rs::a_plan_waiting_for_approval_is_shown_counted_and_cleared_by_approval | scenario |
| Session states | blocked only clears on evidence | R12 | src/model/machine/tests.rs::only_evidence_clears_a_block | unit |
| Session states | an approved permission clears when the file turns busy; never a question | R12 | tests/scenarios/states.rs::approving_a_permission_prompt_clears_the_ship_when_the_file_turns_busy, a_busy_file_does_not_clear_a_waiting_question; src/model/machine/fallback/tests/approval.rs | scenario |
| Session states | done, not looked at: `done 5m`, gold lantern, counts as needing you | R32, R34, R36 | tests/scenarios.rs::without_hooks_the_session_file_drives_the_ship_and_a_visit_anchors_it | scenario |
| Session states | done, looked at: Enter or window focus anchors it | R16 | src/app/run/tests.rs::a_done_ship_is_checked_once_a_second_and_a_focus_answer_anchors_it; src/model/machine/tests.rs::visit_anchors_done_only | unit |
| Session states | done replayed at startup older than 30 min | R17 | src/model/machine/tests.rs::settle_replayed_anchors_done_before_the_cutoff | unit |
| Session states | quiet: slack sails and no wake with the label's words, full again with the next sign | ADR236 | src/ui/ships/tests/slack.rs::a_working_ship_goes_slack_when_the_session_turns_quiet_and_full_with_the_next_sign, only_the_quiet_ship_of_a_fleet_goes_slack, a_ship_that_turns_quiet_under_way_sails_on_along_its_way_without_a_wake; src/ui/compose/tests/slack.rs::the_sails_and_the_label_turn_in_one_frame_and_a_sign_brings_both_back | unit |
| Session states | two sessions edited one file: a scrap of net with the same corks at both sterns, gone with the clash | ADR237 | tests/scenarios/clash.rs::two_ships_that_edited_one_file_trail_nets_with_the_same_corks_until_one_leaves; src/model/clash/tests.rs::an_edit_that_changes_who_is_named_changes_no_number, a_tangle_parts_when_the_clash_that_joined_it_is_over_though_no_panel_named_it; src/model/clash/tangle/tests.rs; src/ui/ships/tests/nets.rs::every_ship_of_a_tangle_has_its_corks_wherever_it_lies_and_no_other_ship_has_any, a_ship_under_way_trails_its_net_and_one_whose_session_ended_does_not; src/ui/compose/tests/nets.rs::a_clash_puts_a_net_on_both_ships_and_moves_no_ship_label_or_mark, the_corks_of_a_selected_ship_still_show_beside_the_corner_of_the_selection; src/world/scrap/tests.rs | scenario, unit |
| Session states | error: red flag, `error`, panel `error: ...` | R14, R32, R34 | src/ui/ships/tests.rs::error_shows_half_sails_and_a_red_flag; src/ui/text/tests.rs::done_error_limited_anchored_labels | unit |
| Session states | error in a story, notice sent | R50 | tests/scenarios/states.rs::a_failed_turn_shows_the_error_and_sends_one_notice | scenario |
| Session states | error burns, then clears when the session works again | R16 | src/ui/fx/tests.rs::a_second_error_restarts_and_recovery_ends_the_burn | unit |
| Session states | plan limit with reset time: label, bar in red, no attention, one notice | R14, R36, R50 | tests/scenarios.rs::a_plan_limit_shows_its_reset_without_asking_for_attention_and_notifies_once | scenario |
| Session states | plan limit stays in force until the reset time | R14 | src/model/machine/fallback/tests/once.rs::an_anchored_state_leaves_a_plan_limit_in_force | unit |
| Session states | ended: ship removed at once and sails off | R16 | src/ui/compose/tests/sailing.rs::a_gone_session_sails_off_drawn_but_without_a_label_marker_or_a_position | unit |
| Session states | ended in a story | R10 | tests/scenarios/states.rs::an_ended_session_leaves_the_bar_the_labels_and_the_panel | scenario |
| Session states | session end probes liveness at once | R10 | src/app/sources/tests.rs::a_session_end_event_is_probed_at_once | unit |
| Session states | no hooks: bar notice, state from the session file | R13, R38 | tests/scenarios.rs::without_hooks_the_session_file_drives_the_ship_and_a_visit_anchors_it; src/app/run/tests.rs::row_0_names_missing_hooks_and_the_remote_status | scenario |
| Session states | hooks installed but none seen: panel hint | R37 | src/ui/text/tests.rs::hooks_hint_only_when_installed_and_unseen | unit |
| Session states | sessions starting while running: sail in | R10, R39 | src/world/motion/tests.rs::a_ship_that_comes_later_sails_in_with_the_normal_clamp; src/gallery/voyage/tests.rs::at_startup_every_ship_sails_in_from_the_nearer_edge_and_is_in_place_by_five_seconds | unit |
| Session states | sessions ending while running: sail off | R16 | src/world/motion/tests.rs::a_removed_ship_sails_off_from_its_last_pose_as_a_ghost_and_is_then_forgotten | unit |
| Session states | sessions starting and ending in a story | R10 | tests/scenarios/states.rs::sessions_starting_and_ending_while_running_change_the_count_and_labels | scenario |
| Session states | top bar usage, resets with the offset at that instant | R36 | src/ui/text/tests.rs::top_bar_both_windows_and_counts, reset_text_uses_offset_at_the_reset_instant | unit |
| Session states | top bar usage unknown | R36 | tests/scenarios.rs::a_question_is_shown_counted_and_notified_once_until_answered | scenario |
| Session states | label figures per state, name cleaned | R22, R34 | src/ui/text/tests.rs::blocked_labels_name_reason_and_wait, name_is_cleaned | unit |
| Session states | a ship's label hangs at one spot under its hull whatever else is around, two lines at most; labels may lie over each other | R34 | src/ui/labels/tests.rs::a_labels_spot_and_text_are_the_same_with_any_other_labels_around; src/ui/labels/avoid_tests.rs::a_label_hangs_in_the_same_place_alone_and_among_twelve_ships | unit |
| Session states | gun ports follow context share, red at 90% | R32 | src/ui/ships/tests.rs::ports_turn_red_at_ninety_percent | unit |
| Session states | rig follows the model | R32 | src/ui/ships/tests.rs::rigs_follow_the_model_name | unit |
| Session states | the selected ship has four thin orange corner brackets, painted on the picture and centred exactly on its hull (not its bow tip), at both zooms and both ways | R34, ADR66 | src/ui/marker/tests.rs::the_brackets_are_thin_corners_with_arms_one_pixel_across, the_outer_box_is_symmetric_about_the_ship_at_both_zooms, the_brackets_never_leave_the_rows_they_are_held_between; src/world/fleet_draw/body_tests.rs::the_body_is_the_hull_and_the_masts_over_it_without_the_bow_tip, the_body_is_centred_on_the_hull_for_every_rig_at_both_zooms_and_both_ways, the_marker_is_centred_on_the_hull_and_the_bow_tip_clears_its_sides, a_cold_ships_body_holds_its_whole_block_of_ice_from_the_first_of_it, the_brackets_round_a_cold_ship_clear_the_crystal_and_hold_all_of_it, a_cold_ships_body_is_centred_on_its_block_of_ice_which_holds_the_hull; src/ui/compose/tests.rs::coarse_frame_puts_the_picture_labels_and_bars_where_they_belong | unit |
| Session states | the brackets blink once a second in whole frames: a flare frame, two at rest, two stepped a pixel in, every phase a saturated neon orange | ADR66 | src/ui/marker/tests.rs::a_blink_is_a_flare_frame_two_at_rest_and_two_stepped_in_each_second, every_phase_is_a_saturated_neon_orange_and_the_pulse_is_mild, the_flare_paints_where_the_lit_phase_does_in_its_own_colour, the_dim_phase_steps_one_pixel_in_and_leaves_the_lit_places_bare | unit |
| Session states | the brackets' cells are free of text, but for letters a label laid first keeps; no label moves for them | R34, ADR66 | src/ui/marker/tests.rs::the_reserved_cells_are_the_ones_the_bars_touch, the_reserved_cells_hold_both_places_of_the_brackets_so_no_label_moves_as_they_blink; src/ui/labels/tests.rs::a_reserved_cell_draws_nothing_and_is_never_written_over; src/ui/compose/tests/overlap.rs::the_selection_marker_never_cuts_another_ships_label; tests/scenarios/states.rs::the_selection_marker_never_cuts_a_blocked_ships_label | unit |

## Notices

| Area | Row | R | Covered by | Kind |
|---|---|---|---|---|
| Notices | sent once when blocked, not repeated | R50 | tests/scenarios.rs::a_question_is_shown_counted_and_notified_once_until_answered | scenario |
| Notices | body names the tool, never the command | R50 | tests/scenarios.rs::a_permission_prompt_is_labelled_at_once_and_its_notice_hides_the_command | scenario |
| Notices | one per plan-limit reset time | R50 | tests/scenarios.rs::a_plan_limit_shows_its_reset_without_asking_for_attention_and_notifies_once; src/model/notify/tests.rs::plan_limit_once_per_reset_time | scenario |
| Notices | sent once on error | R50 | src/model/notify/tests.rs::errored_once | unit |
| Notices | replay at startup notifies nothing | R17 | src/model/notify/tests.rs::replay_before_start_is_dropped_for_good | unit |
| Notices | held for a focus check, sent when the window is not focused | R50 | src/app/run/tests.rs::a_notice_whose_window_is_not_focused_is_sent_with_its_words | unit |
| Notices | held while focused: dropped | R50 | src/app/run/tests.rs::a_notice_whose_window_is_focused_is_dropped | unit |
| Notices | unanswered check sends at the hold limit | R50 | src/app/run/tests.rs::an_unanswered_notice_is_sent_at_hold_ms_and_not_before | unit |
| Notices | silent, with a title and body | R50 | src/ui/text/tests.rs::notice_text_each_kind | unit |
| Notices | a failed send flashes once | R50 | src/app/run/tests/notices.rs::only_the_first_failed_notification_raises_a_flash | unit |
| Notices | click switches to the session's window | R50 | src/app/state/tests.rs::a_click_switches_to_the_window_of_the_notice_target | unit |
| Notices | click parsed from the terminal | R50 | term/input/tests.rs::notification_click_both_terminators | unit |
| Notices | click on an ended session flashes, switches nothing | R50 | src/app/state/tests.rs::a_click_for_a_session_that_ended_flashes_and_switches_nothing | unit |
| Notices | click on a session now in another pid | R50 | src/app/state/tests.rs::a_click_for_a_session_now_in_another_pid_switches_nothing | unit |
| Notices | click through a real terminal | R50 | scripts/live-kitty.sh | real-session |
| Notices | the reason window switching is unavailable shows in the bar | R38 | src/app/run/tests.rs::row_0_names_missing_hooks_and_the_remote_status | unit |

## Terminal

| Area | Row | R | Covered by | Kind |
|---|---|---|---|---|
| Terminal | focus in parsed | R50 | term/input/tests.rs::cursor_report_and_focus | unit |
| Terminal | focus in changes what the app shows | R16 | tests/scenarios/terminal.rs::focus_in_on_a_done_ships_window_anchors_it | scenario |
| Terminal | focus out parsed, and the app ignores it | R50 | term/input/tests.rs::cursor_report_and_focus; src/app/state/tests.rs::focus_answers_are_kept_until_the_next_tick_takes_them | unit |
| Terminal | 136x40 (the story size) | R30 | tests/scenarios.rs::q_quits_and_the_last_bytes_leave_the_alternate_screen | scenario |
| Terminal | 136x40 frame layout | R30 | src/ui/compose/tests.rs::coarse_frame_puts_the_picture_labels_and_bars_where_they_belong | unit |
| Terminal | 272x80: the picture fills the window, labels at scale 1 | R30 | src/ui/compose/tests.rs::fit_holds_the_picture_in_any_window_of_136_x_40_or_more, a_big_frame_draws_its_labels_at_scale_one | unit |
| Terminal | a larger window is filled to its last row and column | R30 | src/ui/compose/tests.rs::a_larger_window_is_filled_to_its_last_row_and_column | unit |
| Terminal | 272x80 through the app loop | R30 | tests/scenarios/terminal.rs::a_272_by_80_window_shows_the_fleet_and_takes_keys | scenario |
| Terminal | too small: one centred line, rest black | R30 | src/ui/compose/tests.rs::too_small_is_black_with_one_centred_message | unit |
| Terminal | too small through the app loop | R30 | tests/scenarios/terminal.rs::a_window_too_small_shows_only_the_size_message | scenario |
| Terminal | back from too small to a full picture | R30 | tests/scenarios/terminal.rs::growing_from_too_small_to_full_size_redraws_the_whole_picture | scenario |
| Terminal | a mid-run resize redraws | R30 | scripts/e2e-pty.py::case_resize; term/kitty/tests.rs::poll_input_decodes_keys_split_resizes_and_passes_replies_through | pty |
| Terminal | resize wins over the startup size probe | R30 | term/kitty/tests.rs::a_resize_during_the_probe_wins_over_stty_size | unit |
| Terminal | no text sizing reply leaves text scale off | R30 | term/kitty/tests.rs::no_probe_reply_means_no_text_scale_after_the_probe_timeout | unit |
| Terminal | SIGTERM ends the loop, screen restored | R60 | tests/scenarios.rs::a_termination_signal_ends_the_loop_and_the_screen_is_given_back; term/kitty/tests/signals/tests.rs::each_termination_signal_sets_the_flag_open_registers_and_the_child_ends_normally | scenario |
| Terminal | the process ends as the signal after restoring | R60 | src/commands/tests.rs::run_ended_by_a_signal_ends_as_that_signal_after_restoring | unit |
| Terminal | SIGHUP ends it, screen restored | R60 | term/kitty/tests/signals/tests.rs::each_termination_signal_sets_the_flag_open_registers_and_the_child_ends_normally; scripts/e2e-pty.py::case_closed_stdin | pty |
| Terminal | a second signal ends a hung loop | R60 | term/kitty/tests/signals/tests.rs::a_second_signal_ends_a_process_whose_loop_hangs | unit |
| Terminal | closed stdin ends the program | R60 | scripts/e2e-pty.py::case_closed_stdin; term/tty/tests.rs::spawn_reader_stops_on_a_read_error | pty |
| Terminal | q restores terminal modes | R60 | scripts/e2e-pty.py::case_launch, case_quit_keys | pty |
| Terminal | bracketed paste (mode 2004) is switched on at start and off at exit | R44, R60 | scripts/e2e_pty_cases.py::case_paste_modes | pty |
| Terminal | exit after a present error restores the terminal | R60 | src/app/run/tests.rs::a_frame_that_cannot_be_presented_ends_the_loop_with_the_error; term/kitty/tests.rs::drop_writes_leave_and_restores_the_saved_mode | unit |
| Terminal | exit from the settings screen restores the terminal | R60 | tests/scenarios/terminal.rs::leaving_from_the_settings_screen_restores_the_terminal | scenario |
| Terminal | exit from inside rename restores the terminal | R60 | tests/scenarios/terminal.rs::leaving_from_inside_rename_restores_the_terminal | scenario |
| Terminal | exit after a resize restores the terminal | R60 | scripts/e2e-pty.py::case_resize | pty |
| Terminal | control characters never reach the terminal | R61 | src/ui/compose/tests.rs::no_control_char_reaches_the_frame_even_for_a_wide_name | unit |
| Terminal | only changed cells are written | R39 | src/world/scene/tests.rs::a_held_beam_adds_no_changed_cells_while_idle | unit |

## Animations and visual events

Every gallery entry is a row (all 34 in `src/gallery/entries.rs`). All of them also run in
`src/gallery/tests.rs::every_registered_entry_renders_the_same_frames_and_a_gif_of_them_every_time`;
the cell names the entry's own module test. A gallery entry is a generator: it draws, nobody
looks.

| Area | Row | R | Covered by | Kind |
|---|---|---|---|---|
| Animations | gallery: test-pattern | - | src/gallery/samples.rs::the_test_pattern_scrolls_one_column_per_frame_through_a_full_cycle; src/gallery/pins.rs::test_pattern | generator |
| Animations | gallery: text-raster | R22 | src/gallery/samples.rs::the_text_sample_draws_its_cjk_char_as_a_box; src/gallery/pins.rs::text_raster | generator |
| Animations | gallery: sea-aurora | R39 | src/gallery/backdrop.rs::the_sea_entries_show_one_frame_per_four_second_sea_step; src/gallery/pins.rs::sea_aurora | generator |
| Animations | gallery: drift-ice | R39 | src/gallery/backdrop.rs::the_sea_entries_show_one_frame_per_four_second_sea_step; src/gallery/pins.rs::drift_ice | generator |
| Animations | gallery: ship-rigs | R32 | src/gallery/ship_sprite.rs::the_rigs_entry_has_one_frame_per_sail_state; src/gallery/pins.rs::ship_rigs | generator |
| Animations | gallery: ship-gunports | R32 | src/gallery/ship_sprite.rs::the_gunports_entry_runs_from_dark_to_red; src/gallery/pins.rs::ship_gunports | generator |
| Animations | gallery: labels-overlap | R34 | src/gallery/labels.rs::labels_stay_on_their_rows_while_the_ships_overlap; src/gallery/pins.rs::labels_overlap | generator |
| Animations | gallery: selection-clearance | R34 | src/gallery/labels.rs::the_selection_marker_sits_on_one_ship_at_a_time; src/gallery/pins.rs::selection_clearance | generator |
| Animations | gallery: lighthouse-lamp | R33 | src/gallery/things.rs::the_entry_has_a_calm_part_and_a_whole_turn_that_closes; src/gallery/pins.rs::lighthouse_lamp | generator |
| Animations | gallery: layout-slots | R31 | src/gallery/layout.rs::every_arrangement_is_held_for_the_same_frames; src/gallery/pins.rs::layout_slots | generator |
| Animations | gallery: sea-routes | R39 | src/gallery/route.rs::each_frame_adds_one_route_over_the_bare_harbour; src/gallery/pins.rs::sea_routes | generator |
| Animations | gallery: hud-events | R36 | src/gallery/hud/tests.rs::the_top_bar_events_show_in_their_colours; src/gallery/pins.rs::hud_events | generator |
| Animations | gallery: panel-rename | R43 | src/gallery/hud/tests.rs::the_rename_frames_end_with_the_new_name; src/gallery/pins.rs::panel_rename | generator |
| Animations | gallery: settings-screen | ADR19 | src/gallery/settings.rs::the_frames_open_change_and_close_cleanly; src/gallery/pins.rs::settings_screen | generator |
| Animations | gallery: ship-motion | R39 | src/gallery/fleet_draw.rs::the_bob_cycle_comes_back_to_where_it_began; src/gallery/pins.rs::ship_motion | generator |
| Animations | gallery: spotlight-beam | R33 | src/gallery/fleet_draw.rs::the_beam_lights_a_ship_and_glides_to_the_next; src/gallery/pins.rs::spotlight_beam | generator |
| Animations | gallery: snowfall | R39 | src/gallery/fleet_draw.rs::each_snow_step_is_held_for_a_step_of_frames_and_every_step_differs; src/gallery/pins.rs::snowfall | generator |
| Animations | gallery: flare-fire | R32 | src/gallery/distress.rs::the_ship_burns_between_the_error_and_the_return_to_work; src/gallery/pins.rs::flare_fire | generator |
| Animations | gallery: ship-voyage | R31 | src/gallery/voyage/tests.rs::the_ship_sails_in_small_steps_rests_in_each_slot_and_comes_back_to_where_it_began; src/gallery/pins.rs::ship_voyage | generator |
| Animations | gallery: startup-sail-in | R31 | src/gallery/voyage/tests.rs::at_startup_every_ship_sails_in_from_the_nearer_edge_and_is_in_place_by_five_seconds; src/gallery/pins.rs::startup_sail_in | generator |
| Animations | gallery: sail-off | R16 | src/gallery/voyage/tests.rs::a_ship_that_leaves_sails_off_and_the_rest_of_the_fleet_stays_put; src/gallery/pins.rs::sail_off | generator |
| Animations | gallery: ship-states | R32 | src/gallery/ship_looks.rs::every_state_is_held_and_the_ship_changes_between_states; src/gallery/pins.rs::ship_states | generator |
| Animations | gallery: limp-sails, limp-sails-close | ADR236 | src/gallery/limp.rs::the_three_sessions_turn_quiet_and_show_life_again_one_after_another, the_close_up_goes_slack_for_its_two_middle_seconds; src/gallery/pins.rs::limp_sails, limp_sails_close | generator |
| Animations | gallery: crossed-nets, crossed-nets-close | ADR237 | src/gallery/nets.rs::the_three_pairs_come_one_after_another_and_go_in_another_order, the_close_up_shows_every_cork_in_its_two_middle_seconds_only; src/gallery/pins.rs::crossed_nets, crossed_nets_close | generator |
| Animations | gallery: scene-tick | R39 | src/gallery/scene.rs::the_tick_shows_ten_seconds_with_the_sea_stepping_at_four; src/gallery/pins.rs::scene_tick | generator |
| Animations | gallery: scene-alarm | R36 | src/gallery/scene.rs::the_alarm_starts_after_a_calm_second_and_turns_once; src/gallery/pins.rs::scene_alarm | generator |
| Animations | gallery: scene-vs-reference | - | src/gallery/scene_reference.rs::the_second_frame_is_the_scene_block_by_block; tests/art_scene.rs::the_scene_matches_the_reference; src/gallery/pins.rs::scene_vs_reference | generator |
| Animations | gallery: frame-states | R36, R37 | src/gallery/compose.rs::the_bar_and_panel_follow_the_session_through_its_states; src/gallery/pins.rs::frame_states | generator |
| Animations | gallery: frame-selection | R40 | src/gallery/compose.rs::the_selection_visits_each_ship_for_half_a_hold; src/gallery/pins.rs::frame_selection | generator |
| Animations | gallery: sea-ice | ADR19 | src/gallery/ice.rs::the_ice_grows_with_each_step_and_thaws_away_after_the_reset; src/gallery/pins.rs::sea_ice | generator |
| Animations | gallery: ice-follows-setting | ADR19 | src/gallery/ice.rs::the_setting_story_moves_the_ice_with_each_stage; src/gallery/pins.rs::ice_follows_setting | generator |
| Animations | gallery: freeze-over | R14 | src/gallery/frost.rs::the_ships_freeze_over_hold_and_clear; src/gallery/pins.rs::freeze_over | generator |
| Animations | gallery: compaction-sweep | R19, R32 | src/gallery/sweep.rs::the_ship_changes_through_the_sweep_and_then_holds_its_new_ports; src/gallery/pins.rs::compaction_sweep | generator |
| Animations | gallery: dories | R18 | src/gallery/dory.rs::the_dories_are_drawn_while_moored_and_gone_while_sailing; src/gallery/pins.rs::dories | generator |
| Animations | gallery: catch-levels | R18 | src/gallery/catch.rs::four_ships_stand_at_levels_zero_to_three_and_one_has_dories; src/gallery/pins.rs::catch_levels | generator |
| Animations | gallery: frost-fair, frost-fair-204x60 | ADR239 | src/gallery/fair.rs::the_story_opens_with_bare_ice_loses_a_tent_at_each_cut_and_ends_on_open_water; src/gallery/pins.rs::frost_fair | generator |
| Animations | gallery: harbour-everything | R31, R32 | src/gallery/everything.rs::the_harbour_shows_every_state, eight_seconds_of_frames_that_move; src/gallery/pins.rs::harbour_everything | generator |
| Animations | gallery GIFs are the same every run | - | src/gallery/tests.rs::write_entries_writes_a_gif_per_entry_and_the_page_the_same_every_time | generator |
| Animations | snow changes every 0.8 s, only on land | R39 | src/world/scene/tests.rs::the_snow_steps_every_0_8_s_a_whole_number_of_times_a_clock_period; src/world/shore/tests.rs::snow_covers_the_land_and_only_the_land | animation |
| Animations | sea sparkle (aurora glints on the sea) | R39 | src/world/backdrop/tests.rs::painting_is_pure_and_t_moves_only_the_aurora_and_the_swell | animation |
| Animations | aurora under the top bar | R39 | src/world/backdrop/tests.rs::the_top_of_the_sky_is_the_gradient_and_the_top_bar_rows_hold_no_aurora | animation |
| Animations | sea steps every four seconds | R39 | src/world/scene/tests.rs::the_sea_steps_every_four_seconds_a_whole_number_of_times_a_clock_period | animation |
| Animations | sea ice grows, fills, thaws | ADR19 | src/world/ice/tests.rs::full_ice_covers_the_fishing_grounds_and_leaves_the_harbour_open; src/world/scene/tests/ice.rs::a_big_drop_thaws_in_ten_steps_over_four_seconds | animation |
| Animations | sea ice follows the chosen limit | ADR19 | src/ui/compose/tests/ice.rs::the_ice_follows_the_chosen_window_and_auto_prefers_the_five_hour_one | animation |
| Animations | frost on a limited ship | R14 | src/world/frost/tests.rs::the_frost_share_climbs_over_three_seconds_and_holds; src/ui/fx/tests.rs::only_a_limited_ship_is_frozen_even_while_the_plan_limit_holds | animation |
| Animations | compaction sweep over the gun ports | R19 | src/world/sweep/tests.rs::the_lit_share_shrinks_linearly_to_dark_then_holds | animation |
| Animations | lighthouse beam glides between blocked ships | R33 | src/world/scene/tests.rs::the_beam_glides_from_one_blocked_ship_to_the_next_and_goes_out_with_none | animation |
| Animations | lamp turns red in the alarm | R36 | src/world/scene/tests.rs::the_alarm_turns_the_lamp_red; src/ui/compose/tests.rs::the_plan_limit_turns_the_alarm_on | animation |
| Animations | distress flare and fire on error | R32 | src/world/distress/tests.rs::a_fresh_error_draws_the_flare_above_the_ship_and_an_old_one_does_not | animation |
| Animations | voyage between zones | R31 | src/world/motion/tests.rs::a_ship_sails_from_its_old_slot_to_its_new_berth_along_the_route | animation |
| Animations | route motion round the island | R31 | src/world/route/tests.rs::the_east_fishing_grounds_reach_the_west_wharf_round_the_island | animation |
| Animations | harbour: piers and wharves | R31 | src/world/shore/tests.rs::harbour_draws_at_every_wharf_and_leaves_the_sky | animation |
| Animations | harbour fleet moored in its zones | R31 | src/ui/ships/tests.rs::zones_map_to_areas | animation |
| Animations | dories lowered and hauled for subagents | R18 | src/world/dory/tests.rs::two_subagents_lower_two_dories_that_are_out_after_two_seconds | animation |
| Animations | catch gulls by catch level | R18 | src/world/catch/tests.rs::levels_one_two_and_three_draw_one_two_and_four_gulls | animation |
| Animations | fish flick | R18 | src/world/catch/tests.rs::a_fish_flicks_up_and_back_into_the_water_in_the_gull_white | animation |
| Animations | HUD: bar and panel colours by role | R36, R37 | src/ui/hud/tests.rs::tones_follow_the_roles | animation |
| Animations | label changes with the state | R34 | src/ui/text/tests.rs::done_error_limited_anchored_labels | animation |
| Animations | ship look changes with the state | R32 | src/ui/ships/tests.rs::done_furls_with_a_gold_lantern_and_a_cable | animation |
| Animations | ships bob one pixel | R39 | src/world/frost/tests.rs::a_frozen_ship_does_not_bob_and_a_free_one_does | animation |
| Animations | ambient motion changes few pixels between frames | R60 | src/world/catch/tests.rs::a_heavy_ship_changes_few_pixels_between_frames_and_stays_in_its_box | animation |
| Animations | every effect on a running app clock, end to end | R39 | tests/scenarios/effects.rs::effect_words_come_and_go_on_the_apps_clock_within_rule_6 (words, rule 6); tests/scenarios/drawn.rs::a_subagent_puts_a_dory_on_the_water_and_hauling_it_takes_it_off, an_error_draws_a_flare_then_flames_and_a_new_prompt_clears_them, a_compaction_sweeps_the_gun_ports_dark_and_the_sweep_ends, the_spotlight_glides_to_the_next_waiting_ship_and_rests, a_new_ship_sails_in_and_then_lies_in_its_place, a_ship_that_starts_work_sails_to_the_fishing_grounds_and_settles, a_blocked_ship_sails_to_the_pier_and_the_alarm_lamp_lights, a_plan_limit_freezes_the_ship_over_and_the_ice_settles, a_session_that_ends_sails_off_and_is_gone (drawn) | scenario |
| Animations | the real picture in kitty | R39 | scripts/live-kitty.sh | real-session |
