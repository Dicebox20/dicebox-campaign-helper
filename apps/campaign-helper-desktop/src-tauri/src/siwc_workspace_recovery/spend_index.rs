//! Read-only claims observed in explicitly supplied record streams.
//! A claim digest is not owner consent, a global ledger, or proof that all
//! enrolled journals were enumerated. Empty results are not clearance.
use super::{phase,Operation,TransactionRecord};
use std::collections::BTreeSet;

const MAX_STREAMS:usize=1024;
const MAX_RECORDS_PER_STREAM:usize=11;
#[derive(Clone,Debug,PartialEq,Eq)]
pub(crate) struct ObservedSpend{
    pub transaction_id:String,
    pub operation:Operation,
    pub owner_approval_digest:String,
    pub spend_entry_sha256:String,
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) enum SpendIndexError{ScopeLimit,InvalidStream,DuplicateTransaction,DuplicateApprovalClaim,MissingClaim}
pub(crate) fn observe_supplied_streams(streams:&[&[TransactionRecord]])
    ->Result<Vec<ObservedSpend>,SpendIndexError>{
    if streams.len()>MAX_STREAMS{return Err(SpendIndexError::ScopeLimit);}
    let mut transactions=BTreeSet::new();
    let mut approvals=BTreeSet::new();
    let mut output=Vec::new();
    for stream in streams{
        if stream.len()>MAX_RECORDS_PER_STREAM{return Err(SpendIndexError::ScopeLimit);}
        phase::validate_stream(stream).map_err(|_|SpendIndexError::InvalidStream)?;
        let record=stream.last().ok_or(SpendIndexError::InvalidStream)?;
        if !transactions.insert(record.transaction_id.clone()){
            return Err(SpendIndexError::DuplicateTransaction);
        }
        if let Some(approval)=record.owner_approval_digest.as_ref(){
            // The spend-entry digest includes transaction identity. It differs
            // for the same approval digest reused under a different transaction.
            // Index the original approval claim instead; retain both bindings.
            if !approvals.insert(approval.clone()){
                return Err(SpendIndexError::DuplicateApprovalClaim);
            }
            output.push(ObservedSpend{transaction_id:record.transaction_id.clone(),
                operation:record.operation,owner_approval_digest:approval.clone(),
                spend_entry_sha256:record.token_spend_entry_sha256.clone().ok_or(SpendIndexError::MissingClaim)?});
        }
    }
    Ok(output)
}
#[cfg(test)]
mod tests{
    use super::*;
    use crate::siwc_workspace_recovery::{phase::{PreviewInput,NextEntry},FileIdentity};
    fn stream(id:&str,approval:&str,operation:Operation)->Vec<TransactionRecord>{
        let r=phase::preview_candidate(PreviewInput{transaction_id:id.repeat(32),operation,
            root_identity:FileIdentity{volume:1,file_index:1},original_identity:FileIdentity{volume:1,file_index:2},
            source_sha256:"b".repeat(64),destination_sha256:"c".repeat(64),
            relative_path:"apps/campaign-helper-desktop/src/example.ts".into()}).unwrap();
        let n=phase::next_candidate(&r,NextEntry::ApprovalSpendCandidate{approval_digest:approval.repeat(64)}).unwrap();
        vec![r,n]
    }
    #[test]fn same_approval_claim_in_distinct_transactions_is_denied(){
        let a=stream("a","d",Operation::Apply);let b=stream("f","d",Operation::OwnerRollback);
        assert_ne!(a[1].token_spend_entry_sha256,b[1].token_spend_entry_sha256);
        assert_eq!(observe_supplied_streams(&[&a,&b]),Err(SpendIndexError::DuplicateApprovalClaim));
        let c=stream("f","e",Operation::OwnerRollback);
        assert_eq!(observe_supplied_streams(&[&a,&c]).unwrap().len(),2);
        assert_eq!(observe_supplied_streams(&[&a,&a[..1]]),Err(SpendIndexError::DuplicateTransaction));
        assert!(observe_supplied_streams(&[&a[..1]]).unwrap().is_empty());
    }
}
