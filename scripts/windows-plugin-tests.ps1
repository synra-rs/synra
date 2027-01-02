# Run only the native plugin window checks. Build the guest separately with
# ./scripts/roundtrip.ps1 -GuestOnly and prepare the Synra file review fixture.
$ErrorActionPreference = 'Stop'
$previous = $env:SYNRA_ROUNDTRIP_WASM
$previousPackage = $env:SYNRA_PLUGIN_PACKAGE
$iterations = $env:ITERATIONS
Push-Location (Split-Path $PSScriptRoot -Parent)
try {
    if (!$env:SYNRA_PLUGIN_PACKAGE) {
        $env:SYNRA_PLUGIN_PACKAGE = (Resolve-Path -LiteralPath '../synra-plugin-synra/dist/synra.synra').Path
    }
    $env:SYNRA_ROUNDTRIP_WASM = (Resolve-Path -LiteralPath 'fixtures/roundtrip/dist/plugin.wasm').Path
    # The lifetime test already exercises fifty windows and a real plugin worker.
    $env:ITERATIONS = '1'
    $options = @(
        '--frozen', '-p', 'synra-app-ui', '-p', 'synra-host',
        '--features', 'smoke,gpui/leak-detection', '--',
        'live::surface_tests', 'guest::registry', 'renderer::action',
        'renderer::editors::tests::scrolling', 'renderer::editors::tests::keyboard',
        'retained_handle_must_be_reported',
        'roundtrip::two_real_guests_reply_with_a_correlated_business_result',
        'roundtrip::views::', 'roundtrip::protocol::', 'roundtrip::scope::',
        '--include-ignored', '--test-threads=1', '--color=never'
    )
    # The SDK guest has no external package dependencies. The Windows review
    # tests use separately built packages supplied by native-plugin.ps1.
    if (!$env:SYNRA_STARTER_PACKAGE) {
        $options += @('--skip', 'live::surface_tests::approval::')
    }
    if (!$env:SYNRA_HOTKEY_PACKAGE) {
        $options += @('--skip', 'live::surface_tests::shortcut_review')
    }
    $output = cargo test @options
    $code = $LASTEXITCODE
    $output
    if ($code) { throw "Plugin window tests failed ($code)" }

    # A filter matching zero tests also exits successfully. Require evidence
    # of each critical scenario, including the detector's negative control.
    foreach ($case in @(
        'desktop_file_click_reviews_a_new_plugin'
        'embedded_file_click_reviews_a_replacement'
        'a_new_peer_cannot_add_an_undeclared_control_to_a_live_page'
        'a_controller_switched_after_start_uses_its_current_role'
        'two_real_guests_reply_with_a_correlated_business_result'
        'exact_grant_only_reaches_the_named_paired_device'
        'unsupported_desktop_controls_block_only_the_window'
        'a_mobile_declaration_cannot_enable_a_desktop_control'
        'mobile_only_gestures_do_not_block_a_desktop_window'
        'revoking_after_a_queued_click_prevents_publication_and_replay'
        'retained_handle_must_be_reported'
        'focus_survives_a_pending_click_label_change_and_grid_move'
        'tab_reveals_editors_and_submit_buttons_without_resetting_manual_scroll'
        'tab_reveals_a_grid_row_and_shift_tab_returns_to_the_top'
        'file_focus_survives_a_read_but_never_moves_to_a_different_peer'
        'held_enter_cannot_cross_a_publication_even_with_identical_buttons'
        'rebind_disable_or_replace_releases_focus_without_selecting_a_neighbor'
        'changes_during_a_read_collapse_to_one_followup_and_close_wins'
        'closing_fifty_windows_preserves_an_independent_guest_and_releases_every_lease'
        'reinstalling_the_same_package_isolates_old_reads_clicks_and_close_notifications'
        'reloading_replaces_only_the_selected_session_and_rejects_old_actions'
        'reload_closes_the_old_window_and_expires_a_pending_decision'
        'failed_reload_stops_the_old_guest_until_a_verified_retry'
    )) {
        if (!($output -match "::${case} \.\.\. ok$")) {
            throw "Missing successful test: $case"
        }
    }
} finally {
    Pop-Location
    $env:SYNRA_ROUNDTRIP_WASM = $previous
    $env:SYNRA_PLUGIN_PACKAGE = $previousPackage
    $env:ITERATIONS = $iterations
}
