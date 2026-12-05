//! DCH owner-enrolled build SOURCE INVENTORY ONLY. Never builds, runs Git,
//! promotes an artifact, or authorizes a source change.
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::path::Path;
#[cfg(test)] use std::{fs, path::PathBuf};

const DENIED: &str = "DCH_BUILD_INVENTORY_DENIED";
const MAX_SOURCE_BYTES: u64 = 2_000_000;
const INPUTS: &[&str] = &[
    "apps/campaign-helper-desktop/src-tauri/Cargo.toml",
    "apps/campaign-helper-desktop/src-tauri/src/lib.rs",
    "apps/campaign-helper-desktop/src-tauri/src/siwc_test_runner.rs",
    "apps/campaign-helper-desktop/src-tauri/src/siwc_workspace_edits.rs",
    "apps/campaign-helper-desktop/src/App.tsx",
    "apps/campaign-helper-desktop/src/ChatPanel.tsx",
    "apps/campaign-helper-desktop/src/DevelopmentReviewBubble.tsx",
    "package.json",
];

use crate::siwc_build_inventory_read as bounded_reader;

fn inspect_at(root: &Path) -> Result<Value, &'static str> {
    if !root.is_absolute() { return Err(DENIED); }
    if !root.join(".git").exists() || !root.join("package.json").is_file() {
        return Err(DENIED);
    }
    let mut entries = Vec::with_capacity(INPUTS.len());
    let mut combined = Sha256::new();
    for relative in INPUTS {
        let content = bounded_reader::read_fixed_file(root, relative, MAX_SOURCE_BYTES)?;
        let hash = format!("{:x}", Sha256::digest(&content));
        combined.update((relative.len() as u64).to_be_bytes());
        combined.update(relative.as_bytes());
        combined.update((content.len() as u64).to_be_bytes());
        combined.update(hash.as_bytes());
        entries.push(json!({"relativePath":relative,"sha256":hash,"bytes":content.len()}));
    }
    Ok(json!({
        "operation":"dicebox.development.build-source-inventory",
        "status":"SOURCE_INVENTORY_ONLY",
        "source":"native-owner-enrolled-checkout",
        "noWrite":true,
        "buildExecuted":false,
        "ownerBuildApprovalRequired":true,
        "promotionEligible":false,
        "candidateDigest":null,
        "sourceGitHead":null,
        "sourceGitTree":null,
        "dirtyState":"NOT_VERIFIED",
        "scope":"fixed-allowlisted-files-not-whole-checkout",
        "sampleDigest":format!("{:x}",combined.finalize()),
        "files":entries,
        "foundryWritesVerified":false
    }))
}

pub(crate) fn validate_receipt(r:&Value)->Result<(),&'static str>{
    let keys=["operation","status","source","noWrite","buildExecuted","ownerBuildApprovalRequired",
        "promotionEligible","candidateDigest","sourceGitHead","sourceGitTree","dirtyState","scope",
        "sampleDigest","files","foundryWritesVerified"];
    let obj=r.as_object().ok_or(DENIED)?;
    if obj.len()!=keys.len() || !keys.iter().all(|k|obj.contains_key(*k))
        || r["operation"]!="dicebox.development.build-source-inventory"
        || r["status"]!="SOURCE_INVENTORY_ONLY" || r["source"]!="native-owner-enrolled-checkout"
        || r["noWrite"].as_bool()!=Some(true) || r["buildExecuted"].as_bool()!=Some(false)
        || r["ownerBuildApprovalRequired"].as_bool()!=Some(true) || r["promotionEligible"].as_bool()!=Some(false)
        || !r["candidateDigest"].is_null() || !r["sourceGitHead"].is_null() || !r["sourceGitTree"].is_null()
        || r["dirtyState"]!="NOT_VERIFIED" || r["scope"]!="fixed-allowlisted-files-not-whole-checkout"
        || r["foundryWritesVerified"].as_bool()!=Some(false){return Err(DENIED);}
    let rows=r["files"].as_array().ok_or(DENIED)?;
    if rows.len()!=INPUTS.len(){return Err(DENIED);}
    let mut combined=Sha256::new();
    for (row,relative) in rows.iter().zip(INPUTS.iter().copied()){
        let obj=row.as_object().ok_or(DENIED)?;
        let hash=row["sha256"].as_str().ok_or(DENIED)?;
        let bytes=row["bytes"].as_u64().ok_or(DENIED)?;
        if obj.len()!=3 || row["relativePath"]!=relative || bytes>MAX_SOURCE_BYTES
            || hash.len()!=64 || !hash.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b)){
            return Err(DENIED);
        }
        combined.update((relative.len() as u64).to_be_bytes());
        combined.update(relative.as_bytes());
        combined.update(bytes.to_be_bytes());
        combined.update(hash.as_bytes());
    }
    if r["sampleDigest"]!=format!("{:x}",combined.finalize()){return Err(DENIED);}
    Ok(())
}
pub(crate) fn inspect() -> Result<Value, &'static str> {
    let root = crate::siwc_workspace_edits::workspace_root()?;
    inspect_at(&root)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};
    fn fixture() -> PathBuf {
        let tick=SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let root=std::env::temp_dir().join(format!("dch-build-inventory-{}-{tick}",std::process::id()));
        fs::create_dir_all(root.join(".git")).unwrap();
        for name in INPUTS {
            let file=root.join(name);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file,format!("synthetic:{name}")).unwrap();
        }
        root
    }
    #[test]
    fn source_inventory_never_authorizes_a_build_or_write() {
        let root=fixture();
        let before=fs::read(root.join(INPUTS[0])).unwrap();
        let receipt=inspect_at(&root).unwrap();
        assert_eq!(receipt["status"],"SOURCE_INVENTORY_ONLY");
        validate_receipt(&receipt).unwrap();
        for (key,val) in [("promotionEligible",json!(true)),("sampleDigest",json!("0".repeat(64))),
            ("buildExecuted",json!(true)),("sourceGitHead",json!("a".repeat(40)))]{
            let mut forged=receipt.clone();forged[key]=val;
            assert!(validate_receipt(&forged).is_err());
        }
        assert_eq!(receipt["promotionEligible"],false);
        assert_eq!(receipt["buildExecuted"],false);
        assert_eq!(receipt["candidateDigest"],Value::Null);
        assert_eq!(receipt["sourceGitHead"],Value::Null);
        assert_eq!(receipt["files"].as_array().unwrap().len(),INPUTS.len());
        assert_eq!(fs::read(root.join(INPUTS[0])).unwrap(),before);
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn changed_source_changes_sample_digest_but_not_promotion_state() {
        let root=fixture();
        let before=inspect_at(&root).unwrap();
        fs::write(root.join(INPUTS[1]),"changed synthetic content").unwrap();
        let after=inspect_at(&root).unwrap();
        assert_ne!(before["sampleDigest"],after["sampleDigest"]);
        assert_eq!(after["promotionEligible"],false);
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn missing_file_is_refused_instead_of_silently_excluded() {
        let root=fixture();
        fs::remove_file(root.join(INPUTS[2])).unwrap();
        assert!(inspect_at(&root).is_err());
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn escape_paths_and_user_selected_targets_are_denied() {
        let root=fixture().canonicalize().unwrap();
        for p in ["../secret","/etc/passwd","src\\lib.rs","apps/../../src.rs"] {
            assert!(bounded_reader::read_fixed_file(&root,p,MAX_SOURCE_BYTES).is_err());
        }
        fs::remove_dir_all(root).unwrap();
    }
}
