//! Native, selected-account, owner-enrolled build PREVIEW only.
//! Cannot start a process, grant owner approval, or inspect arbitrary paths.
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
const DENIED: &str = "DCH_BUILD_PREVIEW_DENIED";
const SCHEMA: &str = "dch.build-preview.v1";
const MAX_REQUEST_BYTES: usize = 1024;
fn valid_digest(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}
pub(crate) fn preview(args: &Value) -> Result<Value, &'static str> {
    validate_args(args)?;
    let inventory = crate::siwc_build_inventory::inspect()?;
    crate::siwc_build_inventory::validate_receipt(&inventory)?;
    from_inventory(args, &inventory)
}
pub(crate) fn validate_args(args:&Value)->Result<(),&'static str> {
    let map = args.as_object().ok_or(DENIED)?;
    if map.len() != 3
        || !map.contains_key("schemaVersion")
        || !map.contains_key("suiteId")
        || !map.contains_key("buildProfile")
    {
        return Err(DENIED);
    }
    if serde_json::to_vec(args).map_err(|_| DENIED)?.len() > MAX_REQUEST_BYTES {
        return Err(DENIED);
    }
    let schema = map["schemaVersion"].as_str().ok_or(DENIED)?;
    let suite = map["suiteId"].as_str().ok_or(DENIED)?;
    let profile = map["buildProfile"].as_str().ok_or(DENIED)?;
    if schema != SCHEMA
        || profile != "disposable-debug"
        || !["selfdev-contracts", "usability-shell"].contains(&suite)
    {
        return Err(DENIED);
    }
    Ok(())
}
fn from_inventory(args:&Value,inventory:&Value)->Result<Value,&'static str>{
    validate_args(args)?;
    let suite=args["suiteId"].as_str().ok_or(DENIED)?;
    let profile=args["buildProfile"].as_str().ok_or(DENIED)?;
    if inventory["operation"] != "dicebox.development.build-source-inventory"
        || inventory["status"] != "SOURCE_INVENTORY_ONLY"
        || inventory["noWrite"] != true
        || inventory["buildExecuted"] != false
        || inventory["promotionEligible"] != false
    {
        return Err(DENIED);
    }
    let hash = inventory["sampleDigest"].as_str().ok_or(DENIED)?;
    if !valid_digest(hash) {
        return Err(DENIED);
    }
    let typed = json!({"schemaVersion":SCHEMA,"suiteId":suite,"buildProfile":profile});
    let request_digest = format!(
        "{:x}",
        Sha256::digest(serde_json::to_vec(&typed).map_err(|_| DENIED)?)
    );
    Ok(json!({
        "operation":"dicebox.development.build-preview",
        "status":"PASS",
        "previewStatus":"NO_WRITE_ONLY",
        "source":"native-owner-enrolled-source-inventory",
        "schemaVersion":SCHEMA,
        "suiteId":suite,
        "buildProfile":profile,
        "requestSha256":request_digest,
        "sourceSampleSha256":hash,
        "sourceGitHead":null,
        "sourceGitTree":null,
        "dirtyState":"NOT_VERIFIED",
        "writerLease":"NOT_VERIFIED",
        "noWrite":true,
        "noFoundryWrite":true,
        "buildExecuted":false,
        "ownerApproved":false,
        "requiresOwnerApproval":true,
        "promotionEligible":false,
        "foundryWritesVerified":false
    }))
}
#[cfg(test)]
mod tests {
    use super::*;
    fn inventory() -> Value {
        json!({"operation":"dicebox.development.build-source-inventory",
        "status":"SOURCE_INVENTORY_ONLY","noWrite":true,
        "noFoundryWrite":true,"buildExecuted":false,
        "promotionEligible":false,"sampleDigest":"b".repeat(64)})
    }
    fn good() -> Value {
        json!({"schemaVersion":SCHEMA,"suiteId":"selfdev-contracts","buildProfile":"disposable-debug"})
    }
    #[test]
    fn safe_preview_only() {
        let r = from_inventory(&good(), &inventory()).unwrap();
        assert_eq!(r["status"], "PASS");
        assert_eq!(r["noWrite"], true);
        assert_eq!(r["buildExecuted"], false);
        assert_eq!(r["ownerApproved"], false);
        assert_eq!(r["promotionEligible"], false);
    }
    #[test]
    fn both_fixed_suites() {
        let mut v = good();
        v["suiteId"] = json!("usability-shell");
        assert!(from_inventory(&v, &inventory()).is_ok());
    }
    #[test]
    fn wrong_version_denied() {
        let mut v = good();
        v["schemaVersion"] = json!("other");
        assert!(from_inventory(&v, &inventory()).is_err());
    }
    #[test]
    fn extra_command_denied() {
        let mut v = good();
        v["command"] = json!("powershell");
        assert!(from_inventory(&v, &inventory()).is_err());
    }
    #[test]
    fn model_owner_approval_denied() {
        let mut v = good();
        v["ownerApproved"] = json!(true);
        assert!(from_inventory(&v, &inventory()).is_err());
    }
    #[test]
    fn production_profile_denied() {
        let mut v = good();
        v["buildProfile"] = json!("production");
        assert!(from_inventory(&v, &inventory()).is_err());
    }
    #[test]
    fn arbitrary_suite_denied() {
        let mut v = good();
        v["suiteId"] = json!("all --watch");
        assert!(from_inventory(&v, &inventory()).is_err());
    }
    #[test]
    fn invalid_inventory_denied() {
        let mut i = inventory();
        i["noWrite"] = json!(false);
        assert!(from_inventory(&good(), &i).is_err());
    }
    #[test]
    fn failed_inventory_denied() {
        let mut i = inventory();
        i["status"] = json!("PASS");
        assert!(from_inventory(&good(), &i).is_err());
    }
    #[test]
    fn forged_source_digest_denied() {
        let mut i = inventory();
        i["sampleDigest"] = json!("abc");
        assert!(from_inventory(&good(), &i).is_err());
    }
    #[test]
    fn empty_args_denied() {
        assert!(from_inventory(&json!({}), &inventory()).is_err());
    }
    #[test]
    fn canonical_request_hash_order() {
        let a = good();
        let b = json!({"buildProfile":"disposable-debug","suiteId":"selfdev-contracts","schemaVersion":SCHEMA});
        assert_eq!(
            from_inventory(&a, &inventory()).unwrap()["requestSha256"],
            from_inventory(&b, &inventory()).unwrap()["requestSha256"]
        );
    }
    #[test]
    fn native_preview_is_denied_or_explicitly_no_write() {
        match preview(&good()) {
            Ok(r) => {
                assert_eq!(r["noWrite"], true);
                assert_eq!(r["buildExecuted"], false);
                assert_eq!(r["ownerApproved"], false);
                assert_eq!(r["promotionEligible"], false);
                assert_eq!(r["sourceGitHead"], Value::Null);
                assert_eq!(r["writerLease"], "NOT_VERIFIED");
            }
            Err(err) => assert_eq!(err, "DCH_SELFDEV_WORKSPACE_BLOCKED"),
        }
    }
}
