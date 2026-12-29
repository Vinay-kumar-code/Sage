use sage_store::SageStore;

// Isolated integration test process so these defaults cannot race other tests.
#[test]
fn defaults_yield_to_saved_preferences_but_offline_is_enforced() {
    std::env::set_var("SAGE_LOCAL_ONLY", "false");
    std::env::set_var("SAGE_GEMINI_LIVE_MODEL", "test-model");
    std::env::set_var("SAGE_GEMINI_LIVE_API_VERSION", "v1beta");
    std::env::set_var("SAGE_THEME_MODE", "light");
    std::env::set_var("SAGE_ACCENT_COLOR", "#123456");
    std::env::set_var("HERMES_PROFILE", "test-profile");
    let store = SageStore::open_in_memory().unwrap();
    let mut settings = store.load_settings().unwrap();
    assert_eq!(settings.providers.gemini_live_model, "test-model");
    assert_eq!(settings.providers.gemini_live_api_version, "v1beta");
    assert_eq!(settings.appearance.theme_mode, sage_core::ThemeMode::Light);
    assert_eq!(settings.appearance.accent_color, "#123456");
    assert_eq!(settings.providers.hermes_profile, "test-profile");

    settings.providers.gemini_live_model = "saved-model".into();
    settings.providers.local_only = false;
    store.save_settings(&settings).unwrap();
    std::env::set_var("SAGE_LOCAL_ONLY", "True");
    let loaded = store.load_settings().unwrap();
    assert_eq!(loaded.providers.gemini_live_model, "saved-model");
    assert!(loaded.providers.local_only);
}
