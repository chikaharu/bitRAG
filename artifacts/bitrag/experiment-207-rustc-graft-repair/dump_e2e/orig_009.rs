fn auto_stage_if_nothing_staged(repo: &git2::Repository) -> bool {
    bool_value(
        repo,
        AUTO_STAGE_IF_NOTHING_STAGED_CONFIG_NAME,
        AUTO_STAGE_IF_NOTHING_STAGED_DEFAULT,
    )
}