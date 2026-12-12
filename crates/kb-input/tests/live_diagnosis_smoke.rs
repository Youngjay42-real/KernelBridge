use kb_core::detect_machine_profile;
use kb_input::{diagnose_special_keys, SpecialKeyFamily};

#[test]
fn live_host_special_keys_diagnosis_runs_cleanly() {
    let profile = detect_machine_profile();
    let diag = diagnose_special_keys(&profile, SpecialKeyFamily::SideVolume, None, None);
    assert!(!diag.steps.is_empty());
    println!("Profile: {} {} ({})", profile.manufacturer, profile.model, profile.kernel_release);
    println!("Diagnosis: {} | strategies: {}", diag.problem_summary, diag.strategies.len());
    for st in &diag.steps {
        println!("  [{}] {}: {}", st.status, st.layer, st.summary);
    }
    for s in &diag.strategies {
        println!("  -> Strategy [{}]: {}", s.id, s.title);
    }
}
