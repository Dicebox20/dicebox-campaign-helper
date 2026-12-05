//! Native, provider-offline ChatGPT account readiness.
 //! This is NOT proof of current OpenAI availability or a valid new ID token.
 //! Client IDs, token bytes, subjects and account labels never leave this read model.
use serde::Serialize;

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Readiness {
    pub schema_version: u8,
    pub source: &'static str,
    pub state: &'static str,
    pub selected_account_saved: bool,
    pub saved_plan_account_exists: bool,
    pub saved_account_count: usize,
    pub user_action_required: bool,
    pub live_provider_verified: bool,
    pub no_provider_calls: bool,
    pub no_model_calls: bool,
    pub no_credential_values_returned: bool,
}

/// Browser consent is underway; avoid touching Credential Manager while it
/// is being updated and do not claim a saved or live connection yet.
pub(crate) fn browser_authorization_in_progress() -> Readiness {
    Readiness {
        schema_version:1,source:"native-siwc-protected-catalog",
        state:"browser_authorization_in_progress",
        selected_account_saved:false,saved_plan_account_exists:false,
        saved_account_count:0,user_action_required:false,
        live_provider_verified:false,no_provider_calls:true,
        no_model_calls:true,no_credential_values_returned:true,
    }
}
pub(crate) fn classify(selected: Option<&str>, options: &[(&str, &str)]) -> Readiness {
    let saved_plan = options.iter().any(|(_, status)| *status == "plan_granted");
    let state = match selected {
        Some(id) => match options.iter().find(|(candidate, _)| *candidate == id).map(|(_, s)| *s) {
            Some("plan_granted") => "saved_account_selected_live_check_pending",
            Some("identity_only") => "selected_account_plan_permission_missing",
            Some("signed_out") => "selected_account_reauthorization_required",
            Some("registration_pending") => "selected_account_registration_incomplete",
            _ => "saved_selection_needs_review",
        },
        None if saved_plan => "saved_account_needs_selection",
        None if options.iter().any(|(_,s)| *s == "registration_pending") => "registration_incomplete",
        None if options.iter().any(|(_,s)| *s == "identity_only") => "plan_permission_missing",
        None if options.iter().any(|(_,s)| *s == "signed_out") => "saved_account_reauthorization_required",
        None => "sign_in_required",
    };
    Readiness {
        schema_version: 1,
        source: "native-siwc-protected-catalog",
        state,
        selected_account_saved: selected.is_some(),
        saved_plan_account_exists: saved_plan,
        saved_account_count: options.len(),
        user_action_required: state != "saved_account_selected_live_check_pending",
        live_provider_verified: false,
        no_provider_calls: true,
        no_model_calls: true,
        no_credential_values_returned: true,
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn distinguishes_unregistered_saved_selected_and_expired_accounts() {
        let cases: Vec<(Option<&str>,Vec<(&str,&str)>,&str)> = vec![
            (None,vec![],"sign_in_required"),
            (None,vec![("a","plan_granted")],"saved_account_needs_selection"),
            (Some("a"),vec![("a","plan_granted")],"saved_account_selected_live_check_pending"),
            (Some("a"),vec![("a","signed_out")],"selected_account_reauthorization_required"),
            (Some("a"),vec![("a","identity_only")],"selected_account_plan_permission_missing"),
            (Some("a"),vec![("a","registration_pending")],"selected_account_registration_incomplete"),
            (Some("other"),vec![("a","plan_granted")],"saved_selection_needs_review"),
            (None,vec![("a","registration_pending")],"registration_incomplete"),
            (None,vec![("a","identity_only")],"plan_permission_missing"),
            (None,vec![("a","signed_out")],"saved_account_reauthorization_required"),
        ];
        for (selected,accounts,expected) in cases {
            let result=classify(selected,&accounts);
            assert_eq!(result.state,expected,"case {expected}");
            assert_eq!(result.saved_account_count,accounts.len());
            assert!(!result.live_provider_verified);
            assert!(result.no_provider_calls && result.no_model_calls);
            assert!(result.no_credential_values_returned);
        }
    }
    #[test]
    fn browser_signin_in_progress_reports_no_connection_until_authorized() {
        let r=browser_authorization_in_progress();
        assert_eq!(r.state,"browser_authorization_in_progress");
        assert!(!r.selected_account_saved && !r.live_provider_verified);
        assert!(!r.user_action_required);
        assert!(r.no_provider_calls && r.no_model_calls);
    }
    #[test]
    fn unreadable_or_unrelated_selection_never_looks_connected() {
        let status=classify(Some("unrelated"),&[("saved","plan_granted")]);
        assert_eq!(status.state,"saved_selection_needs_review");
        assert!(!status.live_provider_verified);
        assert!(status.user_action_required);
    }
    #[test]
    fn already_selected_saved_plan_record_is_not_a_live_provider_proof() {
        let result=classify(Some("real"),&[("real","plan_granted")]);
        assert_eq!(result.state,"saved_account_selected_live_check_pending");
        assert!(!result.user_action_required);
        assert!(!result.live_provider_verified);
        assert!(!serde_json::to_string(&result).unwrap().contains("\"real\""));
    }
}
