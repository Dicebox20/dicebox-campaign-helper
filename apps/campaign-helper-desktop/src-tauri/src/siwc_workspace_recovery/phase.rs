//! Pure construction and validation of the next journal record.
//! A candidate is not a persisted entry, a trusted witness, a spent
//! approval, or permission to execute an operation. The storage and
//! owner-approval adapters must independently establish those facts.
use super::{check_record,expected_slot_names,journal_frame,spend_entry_digest,
    FileIdentity,JournalPhase,Operation,Refusal,TransactionRecord,JOURNAL_SCHEMA_VERSION};

#[derive(Clone,Debug,PartialEq,Eq)]
pub(crate) struct PreviewInput{
    pub transaction_id:String,
    pub operation:Operation,
    pub root_identity:FileIdentity,
    pub original_identity:FileIdentity,
    pub source_sha256:String,
    pub destination_sha256:String,
    pub relative_path:String,
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) enum PhaseError{
    InvalidRecord(Refusal), OutOfOrder, SequenceOverflow, RecordMismatch, FrameInvalid,
}
fn checked(record:&TransactionRecord)->Result<(),PhaseError>{
    check_record(record).map_err(PhaseError::InvalidRecord)
}
pub(crate) fn preview_candidate(input:PreviewInput)->Result<TransactionRecord,PhaseError>{
    let mut r=TransactionRecord{
        version:JOURNAL_SCHEMA_VERSION,transaction_id:input.transaction_id,
        monotonic_sequence:1,operation:input.operation,phase:JournalPhase::PreviewOnly,
        root_identity:input.root_identity,original_identity:input.original_identity,
        staged_identity:None,source_sha256:input.source_sha256,
        destination_sha256:input.destination_sha256,owner_approval_digest:None,
        token_spend_sequence:None,token_spend_entry_sha256:None,
        relative_path:input.relative_path,main_basename:String::new(),
        staged_basename:String::new(),backup_basename:String::new(),
        journal_previous_sha256:None,
    };
    let (main,stage,backup)=expected_slot_names(&r)
        .ok_or(PhaseError::InvalidRecord(Refusal::UnsafeWindowsNameOrAlias))?;
    r.main_basename=main;r.staged_basename=stage;r.backup_basename=backup;
    checked(&r)?;Ok(r)
}
/// Exact requested next entry. Approval digest is a proposed ledger claim,
/// not an owner attestation. A storage adapter must refuse to persist it
/// as spent unless the separate exact owner-authorized ledger commit succeeds.
#[derive(Clone,Debug,PartialEq,Eq)]
pub(crate) enum NextEntry{
    ApprovalSpendCandidate{approval_digest:String},
    StageCreateIntent,
    StageIdentityBound{identity:FileIdentity},
    StageFlushIntent,
    TempBytesDurable,
    BackupRenameIntent,
    BackupMovedObserved,
    InstallRenameIntent,
    InstalledObserved,
    CommitDurable,
}
pub(crate) fn next_candidate(previous:&TransactionRecord,event:NextEntry)
    ->Result<TransactionRecord,PhaseError>{
    checked(previous)?;
    let mut next=previous.clone();
    next.monotonic_sequence=previous.monotonic_sequence.checked_add(1)
        .ok_or(PhaseError::SequenceOverflow)?;
    // Persistent journal links the prior framed bytes, not the typed record digest.
    next.journal_previous_sha256=Some(journal_frame::encode(previous)
        .map_err(|_|PhaseError::FrameInvalid)?.frame_sha256);
    next.phase=match (previous.phase,event){
        (JournalPhase::PreviewOnly,NextEntry::ApprovalSpendCandidate{approval_digest})=>{
            next.owner_approval_digest=Some(approval_digest);
            next.token_spend_sequence=Some(next.monotonic_sequence);
            next.token_spend_entry_sha256=spend_entry_digest(&next);
            JournalPhase::ApprovalSpentDurable
        },
        (JournalPhase::ApprovalSpentDurable,NextEntry::StageCreateIntent)=>JournalPhase::StageCreateIntent,
        (JournalPhase::StageCreateIntent,NextEntry::StageIdentityBound{identity})=>{
            next.staged_identity=Some(identity);JournalPhase::StageIdentityBound
        },
        (JournalPhase::StageIdentityBound,NextEntry::StageFlushIntent)=>JournalPhase::StageFlushIntent,
        (JournalPhase::StageFlushIntent,NextEntry::TempBytesDurable)=>JournalPhase::TempBytesDurable,
        (JournalPhase::TempBytesDurable,NextEntry::BackupRenameIntent)=>JournalPhase::BackupRenameIntent,
        (JournalPhase::BackupRenameIntent,NextEntry::BackupMovedObserved)=>JournalPhase::BackupMovedObserved,
        (JournalPhase::BackupMovedObserved,NextEntry::InstallRenameIntent)=>JournalPhase::InstallRenameIntent,
        (JournalPhase::InstallRenameIntent,NextEntry::InstalledObserved)=>JournalPhase::InstalledObserved,
        (JournalPhase::InstalledObserved,NextEntry::CommitDurable)=>JournalPhase::CommitDurable,
        _=>return Err(PhaseError::OutOfOrder),
    };
    checked(&next)?;Ok(next)
}
/// Validate a stored adjacent pair by reproducing the complete next record.
/// Reject skipped/reordered phases, changed immutable fields, changed
/// approval/stage binding, non-consecutive sequence and prior hash mismatch.
/// This checks consistency only; it never certifies disk durability.
pub(crate) fn validate_successor(previous:&TransactionRecord,next:&TransactionRecord)
    ->Result<(),PhaseError>{
    let event=match next.phase{
        JournalPhase::PreviewOnly=>return Err(PhaseError::OutOfOrder),
        JournalPhase::ApprovalSpentDurable=>NextEntry::ApprovalSpendCandidate{
            approval_digest:next.owner_approval_digest.clone().ok_or(PhaseError::RecordMismatch)?},
        JournalPhase::StageCreateIntent=>NextEntry::StageCreateIntent,
        JournalPhase::StageIdentityBound=>NextEntry::StageIdentityBound{
            identity:next.staged_identity.clone().ok_or(PhaseError::RecordMismatch)?},
        JournalPhase::StageFlushIntent=>NextEntry::StageFlushIntent,
        JournalPhase::TempBytesDurable=>NextEntry::TempBytesDurable,
        JournalPhase::BackupRenameIntent=>NextEntry::BackupRenameIntent,
        JournalPhase::BackupMovedObserved=>NextEntry::BackupMovedObserved,
        JournalPhase::InstallRenameIntent=>NextEntry::InstallRenameIntent,
        JournalPhase::InstalledObserved=>NextEntry::InstalledObserved,
        JournalPhase::CommitDurable=>NextEntry::CommitDurable,
    };
    let candidate=next_candidate(previous,event)?;
    if candidate!=*next{return Err(PhaseError::RecordMismatch);}
    Ok(())
}
/// A persisted stream is only structurally continuous when every adjacent
/// entry matches the deterministic transition above and the first entry
/// is exactly the unspent preview. Empty/incomplete streams are not clearance.
pub(crate) fn validate_stream(records:&[TransactionRecord])->Result<(),PhaseError>{
    let first=records.first().ok_or(PhaseError::RecordMismatch)?;
    checked(first)?;
    if first.phase!=JournalPhase::PreviewOnly||first.monotonic_sequence!=1{
        return Err(PhaseError::OutOfOrder);
    }
    for pair in records.windows(2){validate_successor(&pair[0],&pair[1])?;}
    Ok(())
}
#[cfg(test)]
mod tests{
    use super::*;
    fn preview()->TransactionRecord{
        preview_candidate(PreviewInput{transaction_id:"a".repeat(32),operation:Operation::Apply,
            root_identity:FileIdentity{volume:1,file_index:1},
            original_identity:FileIdentity{volume:1,file_index:2},
            source_sha256:"b".repeat(64),destination_sha256:"c".repeat(64),
            relative_path:"apps/campaign-helper-desktop/src/example.ts".into()}).unwrap()
    }
    #[test]fn exact_record_chain_and_immutable_fields(){
        let mut records=vec![preview()];
        let events=[NextEntry::ApprovalSpendCandidate{approval_digest:"d".repeat(64)},
            NextEntry::StageCreateIntent,NextEntry::StageIdentityBound{identity:FileIdentity{volume:1,file_index:3}},
            NextEntry::StageFlushIntent,NextEntry::TempBytesDurable,NextEntry::BackupRenameIntent,
            NextEntry::BackupMovedObserved,NextEntry::InstallRenameIntent,NextEntry::InstalledObserved,
            NextEntry::CommitDurable];
        for event in events{records.push(next_candidate(records.last().unwrap(),event).unwrap());}
        assert_eq!(records.len(),11);
        validate_stream(&records).unwrap();
        let mut bad=records[4].clone();bad.destination_sha256="e".repeat(64);
        assert!(validate_successor(&records[3],&bad).is_err());
        assert!(validate_successor(&records[2],&records[4]).is_err());
        assert!(next_candidate(records.last().unwrap(),NextEntry::CommitDurable).is_err());
    }
    #[test]fn stage_identity_cannot_be_invented_or_rebound(){
        let r=preview();
        assert!(next_candidate(&r,NextEntry::StageCreateIntent).is_err());
        let a=next_candidate(&r,NextEntry::ApprovalSpendCandidate{approval_digest:"d".repeat(64)}).unwrap();
        let c=next_candidate(&a,NextEntry::StageCreateIntent).unwrap();
        assert!(next_candidate(&c,NextEntry::StageIdentityBound{identity:r.original_identity.clone()}).is_err());
        let s=next_candidate(&c,NextEntry::StageIdentityBound{identity:FileIdentity{volume:1,file_index:3}}).unwrap();
        let mut n=next_candidate(&s,NextEntry::StageFlushIntent).unwrap();
        n.staged_identity=Some(FileIdentity{volume:1,file_index:4});
        assert!(validate_successor(&s,&n).is_err());
    }
}
