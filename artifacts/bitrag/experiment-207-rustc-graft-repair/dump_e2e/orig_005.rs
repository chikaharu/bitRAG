fn assert_log_messages_are(actual_logs: Vec<Value>, expected_logs: Vec<&Value>) {
    assert_eq!(
        actual_logs.len(),
        expected_logs.len(),
        "Log lengths do not match. Found:\n{:?}",
        actual_logs,
    );

    for (actual, expected) in actual_logs.iter().zip(expected_logs.iter()) {
        slog_test::assert_json_matches(actual, expected);
    }
}