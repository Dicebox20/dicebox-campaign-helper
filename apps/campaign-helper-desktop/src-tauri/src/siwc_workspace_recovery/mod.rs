#![forbid(unsafe_code)]
//! DCH T134 — PURE, synthetic-only recovery classifier.
//! There is deliberately NO filesystem, Windows API, network, token issuance,
//! wall-clock, side-effect executor, or automatic replay code in this crate.
//! Caller-supplied observations are treated as untrusted until external,
//! separately approved handle-identity and journal-integrity proofs exist.

use sha2::{Digest,Sha256};

pub const JOURNAL_SCHEMA_VERSION: u32 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operation { Apply, OwnerRollback }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JournalPhase {
    PreviewOnly,
    ApprovalSpentDurable,
    StageCreateIntent,
    StageIdentityBound,
    StageFlushIntent,
    TempBytesDurable,
    BackupRenameIntent,
    BackupMovedObserved,
    InstallRenameIntent,
    InstalledObserved,
    CommitDurable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RestartCause { ProcessCrash, PowerLoss, Unknown }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApiOutcome {
    NotAttempted,
    SuccessObserved,
    FailedUnableToRemoveReplaced1175,
    FailedUnableToMoveReplacement1176,
    FailedUnableToMoveReplacement2_1177,
    FailedOther,
    InterruptedOrUnobserved,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileIdentity { pub volume: u64, pub file_index: u128 }

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileWitness {
    pub identity: FileIdentity,
    pub sha256: String,
    pub regular_file: bool,
    pub reparse: bool,
    pub hardlink_count: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Slot { Missing, Unreadable, Present(FileWitness) }

/// This is a proposed SCHEMA, not implemented persistent I/O. The approved
/// adapter must serialize it canonically with checksum + append-only sequence,
/// stable root/source/stage identity, path, token-spend ledger and flush barriers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TransactionRecord {
    pub version: u32,
    pub transaction_id: String,
    pub monotonic_sequence: u64,
    pub operation: Operation,
    pub phase: JournalPhase,
    pub root_identity: FileIdentity,
    pub original_identity: FileIdentity,
    // Not knowable before stage creation; binding must be durable before stage use.
    pub staged_identity: Option<FileIdentity>,
    pub source_sha256: String,
    pub destination_sha256: String,
    // PreviewOnly is not an approval. No token material in a preview record.
    pub owner_approval_digest: Option<String>,
    pub token_spend_sequence: Option<u64>,
    pub token_spend_entry_sha256: Option<String>,
    pub relative_path: String,
    pub main_basename: String,
    pub staged_basename: String,
    pub backup_basename: String,
    // A hash-chain linkage; a digest is not authentication against native code.
    pub journal_previous_sha256: Option<String>,
}

/// Witness is supplied by a trusted, separately-authorized read-only adapter;
/// this crate CANNOT attest it is accurate. Unknown/inconsistent witness fails.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JournalWitness {
    pub checksum_verified: bool,
    pub versioned_schema_verified: bool,
    pub journal_file_identity_held: bool,
    pub journal_flush_confirmed: bool,
    pub sequence_monotonic: bool,
    pub spent_token_ledger_verified: bool,
    pub spent_token_durable: bool,
    pub token_reused_by_other_transaction: bool,
    pub owner_identity_verified: bool,
    // These are purportedly measured by a future trusted evidence adapter.
    pub record_digest_verified: bool,
    pub journal_sha256: String,
    pub transaction_id: String,
    pub operation: Operation,
    pub phase: JournalPhase,
    pub monotonic_sequence: u64,
    pub journal_previous_sha256: Option<String>,
    pub stage_identity_binding_durable: bool,
    pub windows_namespace_aliases_checked: bool,
    // Every spent-token witness is bound to the same exact transaction,
    // operation, durable ApprovalSpentDurable authorization and token digest.
    pub spent_transaction_id: Option<String>,
    pub spent_operation: Option<Operation>,
    pub spent_authorization_phase: Option<JournalPhase>,
    pub spent_sequence: Option<u64>,
    pub spent_approval_digest: Option<String>,
    pub spent_entry_sha256: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scan {
    pub restart: RestartCause,
    pub api_outcome: ApiOutcome,
    pub observed_root_identity: FileIdentity,
    pub root_path_scoped: bool,
    pub ancestry_handle_bound: bool,
    pub observed_quiescently: bool,
    pub current: Slot,
    pub staged: Slot,
    pub backup: Slot,
    pub journal: JournalWitness,
    pub target_directory_metadata_durability_confirmed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    UnsupportedRecordVersion,
    InvalidRecord,
    UnsafeWindowsNameOrAlias,
    JournalBindingMismatch,
    TokenSpendBindingMismatch,
    StageIdentityNotBound,
    MissingOrUntrustedJournal,
    TokenSpendNotProven,
    TokenReplayOrWrongOwner,
    RootScopeOrIdentityChanged,
    PathNotHandleBoundOrRacePossible,
    NonRegularReparseOrHardlink,
    UnreadableEntry,
    FileIdentityOrHashConflict,
    InconsistentRenameFootprint,
    JournalAheadOrBehindDisk,
    InterruptedFlushNotProven,
    ApiUnableToRemoveReplaced1175,
    ApiUnableToMoveReplacement1176,
    ApiUnableToMoveReplacement2_1177,
    ApiOtherFailureRequiresReinspection,
    ApiInterruptedOrUnobserved,
    PowerLossOrUnknownDurability,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Finding {
    /// All three slots match preview; requires NEW explicit owner approval.
    PreviewIntactAwaitOwnerApproval,
    /// Approval consumed but no mutation observed; NEVER spend it again.
    ApprovalConsumedOriginalIntact,
    /// Temp may exist, but its flush was not durably attested.
    TempExistsFlushUncertain,
    /// Temp flushed; original remains. Do not auto-continue.
    TempDurableOriginalIntact,
    /// Original renamed to .bak and the main path is missing.
    BackupHeldMainPathMissing,
    /// Desired file is installed but transaction not durably committed.
    ReplacementInstalledCommitUncertain,
    /// Journal says committed, backup retained for separately authorized undo.
    CommitObservedBackupRetained,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict { Observe(Finding), Hold(Refusal) }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Decision {
    pub verdict: Verdict,
    pub allow_automatic_replay: bool,
    pub allow_automatic_overwrite: bool,
    pub owner_supervised_only: bool,
}

fn decision(v: Verdict) -> Decision {
    Decision {
        verdict: v,
        allow_automatic_replay: false,
        allow_automatic_overwrite: false,
        owner_supervised_only: true,
    }
}
fn hold(reason: Refusal) -> Decision { decision(Verdict::Hold(reason)) }
fn observe(what: Finding) -> Decision { decision(Verdict::Observe(what)) }
fn hex_lower(s: &str, length: usize) -> bool {
    s.len() == length && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
fn valid_windows_component(s: &str) -> bool {
    if s.is_empty() || s.len()>150 || !s.is_ascii()
        || s.starts_with('.') || s.ends_with('.') || s.ends_with(' ')
        || !s.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'-'||b==b'_'||b==b'.')
        || s.contains("..") {return false;}
    let lower=s.to_ascii_lowercase();
    let stem=lower.split('.').next().unwrap_or("");
    if ["con","prn","aux","nul","conin$","conout$"].contains(&stem){return false;}
    if stem.len()==4 && (stem.starts_with("com") || stem.starts_with("lpt"))
        && stem.as_bytes()[3]>=b'1' && stem.as_bytes()[3]<=b'9' {return false;}
    true
}
fn internal_slot_basename(s:&str)->bool {
    !s.is_empty() && s.len()<=240 && s.is_ascii()
        && s.starts_with('.') && !s.ends_with('.') && !s.ends_with(' ')
        && !s.contains("..")
        && s.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'.'||b==b'-'||b==b'_')
}
fn relative_scoped(s: &str) -> bool {
    let prefix=s.starts_with("apps/campaign-helper-desktop/src/")
        || s.starts_with("apps/campaign-helper-desktop/src-tauri/src/");
    let blocked=["node_modules","target","dist","build","coverage","vendor",
        "backups","snapshots","database","assets","worlds","data","generated",
        "secrets","gen","package-lock.json","cargo.lock","pnpm-lock.yaml",
        "package.json","tauri.conf.json","bun.lockb"];
    prefix && s.len()>2 && s.len()<=180 && s.is_ascii() && !s.contains("..")
        && !s.contains('\\') && !s.contains(':') && !s.contains('\0')
        && s.bytes().all(|b|b.is_ascii_alphanumeric()||b"_./-".contains(&b))
        && !s.split('/').any(|part|!valid_windows_component(part)
            || blocked.contains(&part.to_ascii_lowercase().as_str()))
        && (s.ends_with(".rs")||s.ends_with(".ts")||s.ends_with(".tsx")
            || s.ends_with(".css"))
}
fn valid_id(i: &FileIdentity) -> bool { i.volume != 0 && i.file_index != 0 }
fn pre_creation(p: JournalPhase)->bool {
    matches!(p,JournalPhase::PreviewOnly|JournalPhase::ApprovalSpentDurable
        |JournalPhase::StageCreateIntent)
}
fn op_code(o: Operation)->u8 {match o{Operation::Apply=>1,Operation::OwnerRollback=>2}}
fn phase_code(p: JournalPhase)->u8 {
    match p {
        JournalPhase::PreviewOnly=>1,
        JournalPhase::ApprovalSpentDurable=>2,
        JournalPhase::StageCreateIntent=>3,
        JournalPhase::StageIdentityBound=>4,
        JournalPhase::StageFlushIntent=>5,
        JournalPhase::TempBytesDurable=>6,
        JournalPhase::BackupRenameIntent=>7,
        JournalPhase::BackupMovedObserved=>8,
        JournalPhase::InstallRenameIntent=>9,
        JournalPhase::InstalledObserved=>10,
        JournalPhase::CommitDurable=>11,
    }
}
fn put_u64(b:&mut Vec<u8>,v:u64){b.extend_from_slice(&v.to_le_bytes());}
fn put_str(b:&mut Vec<u8>,v:&str){put_u64(b,v.len() as u64);b.extend_from_slice(v.as_bytes());}
fn put_opt_str(b:&mut Vec<u8>,v:Option<&str>){
    match v {Some(x)=>{b.push(1);put_str(b,x);},None=>b.push(0)}
}
fn put_opt_u64(b:&mut Vec<u8>,v:Option<u64>){
    match v {Some(x)=>{b.push(1);put_u64(b,x);},None=>b.push(0)}
}
fn put_id(b:&mut Vec<u8>,v:&FileIdentity){
    put_u64(b,v.volume);b.extend_from_slice(&v.file_index.to_le_bytes());
}
fn put_opt_id(b:&mut Vec<u8>,v:Option<&FileIdentity>){
    match v {Some(x)=>{b.push(1);put_id(b,x);},None=>b.push(0)}
}
fn sha256_hex(data:&[u8])->String{format!("{:x}",Sha256::digest(data))}

/// Stable, typed domain-separated SHA-256 over the exact consumed-token claim.
/// The v2 schema's token_spend_entry_sha256 has exactly this preimage contract.
/// It is a corruption / consistency digest, NOT authentication against native code.
pub fn spend_entry_digest(r:&TransactionRecord)->Option<String>{
    let approval=r.owner_approval_digest.as_ref()?;
    let seq=r.token_spend_sequence?;
    let mut b=b"DCH:T135:SPEND:V2\0".to_vec();
    put_str(&mut b,&r.transaction_id);
    b.push(op_code(r.operation));
    b.push(phase_code(JournalPhase::ApprovalSpentDurable));
    put_u64(&mut b,seq);
    put_id(&mut b,&r.root_identity);
    put_id(&mut b,&r.original_identity);
    put_str(&mut b,&r.source_sha256);
    put_str(&mut b,&r.destination_sha256);
    put_str(&mut b,approval);
    Some(sha256_hex(&b))
}

/// Stable, typed, domain-separated digest of every v2 record field.
/// Journal envelope must compute this over the exact canonical field order.
pub fn record_digest(r:&TransactionRecord)->String {
    let mut b=b"DCH:T135:JOURNAL:V2\0".to_vec();
    put_u64(&mut b,r.version as u64);
    put_str(&mut b,&r.transaction_id);
    put_u64(&mut b,r.monotonic_sequence);
    b.push(op_code(r.operation));b.push(phase_code(r.phase));
    put_id(&mut b,&r.root_identity);put_id(&mut b,&r.original_identity);
    put_opt_id(&mut b,r.staged_identity.as_ref());
    put_str(&mut b,&r.source_sha256);put_str(&mut b,&r.destination_sha256);
    put_opt_str(&mut b,r.owner_approval_digest.as_deref());
    put_opt_u64(&mut b,r.token_spend_sequence);
    put_opt_str(&mut b,r.token_spend_entry_sha256.as_deref());
    put_str(&mut b,&r.relative_path);
    put_str(&mut b,&r.main_basename);
    put_str(&mut b,&r.staged_basename);put_str(&mut b,&r.backup_basename);
    put_opt_str(&mut b,r.journal_previous_sha256.as_deref());
    sha256_hex(&b)
}

/// Exact, immutable transaction-specific names; no plaintext owner token.
pub fn expected_slot_names(r:&TransactionRecord)->Option<(String,String,String)>{
    if !hex_lower(&r.transaction_id,32) || !relative_scoped(&r.relative_path) {return None;}
    let main=r.relative_path.rsplit('/').next()?.to_owned();
    let action=match r.operation{Operation::Apply=>"edit",Operation::OwnerRollback=>"undo"};
    let tmp=format!(".{main}.dch-{action}-{}.tmp",r.transaction_id);
    let bak=format!(".{main}.dch-{action}-{}.bak",r.transaction_id);
    if !internal_slot_basename(&tmp) || !internal_slot_basename(&bak){return None;}
    Some((main,tmp,bak))
}

fn check_record(r:&TransactionRecord)->Result<(),Refusal>{
    if r.version!=JOURNAL_SCHEMA_VERSION{return Err(Refusal::UnsupportedRecordVersion);}
    if !hex_lower(&r.transaction_id,32)||r.monotonic_sequence==0
        || !valid_id(&r.root_identity)||!valid_id(&r.original_identity)
        || r.root_identity==r.original_identity
        || r.original_identity.volume!=r.root_identity.volume
        || !hex_lower(&r.source_sha256,64)||!hex_lower(&r.destination_sha256,64)
        || r.source_sha256==r.destination_sha256 {
        return Err(Refusal::InvalidRecord);
    }
    if r.monotonic_sequence==1 {
        if r.journal_previous_sha256.is_some(){return Err(Refusal::JournalBindingMismatch);}
    }else if !r.journal_previous_sha256.as_deref()
        .is_some_and(|s|hex_lower(s,64)){return Err(Refusal::JournalBindingMismatch);}
    let Some((main,tmp,bak))=expected_slot_names(r) else {
        return Err(Refusal::UnsafeWindowsNameOrAlias);
    };
    // Exact byte strings and ASCII case folding; reject alternate-cased
    // aliases instead of trying to follow Win32 normalization.
    if r.main_basename!=main||r.staged_basename!=tmp||r.backup_basename!=bak {
        return Err(Refusal::UnsafeWindowsNameOrAlias);
    }
    let lower=[main.to_ascii_lowercase(),tmp.to_ascii_lowercase(),bak.to_ascii_lowercase()];
    if lower[0]==lower[1]||lower[0]==lower[2]||lower[1]==lower[2] {
        return Err(Refusal::UnsafeWindowsNameOrAlias);
    }
    match r.staged_identity.as_ref(){
        None if !pre_creation(r.phase) => return Err(Refusal::StageIdentityNotBound),
        Some(_) if pre_creation(r.phase) => return Err(Refusal::StageIdentityNotBound),
        Some(id) if !valid_id(id)||id.volume!=r.root_identity.volume
            || *id==r.original_identity || *id==r.root_identity =>
                return Err(Refusal::InvalidRecord),
        _=>{}
    }
    match r.phase {
        JournalPhase::PreviewOnly => {
            if r.owner_approval_digest.is_some()||r.token_spend_sequence.is_some()
                ||r.token_spend_entry_sha256.is_some(){
                return Err(Refusal::TokenSpendNotProven);
            }
        }
        _=>{
            let Some(token)=r.owner_approval_digest.as_deref() else {
                return Err(Refusal::TokenSpendNotProven);
            };
            if !hex_lower(token,64)||!r.token_spend_sequence
                .is_some_and(|s|s>0&&s<=r.monotonic_sequence){
                return Err(Refusal::TokenSpendNotProven);
            }
            let calculated=spend_entry_digest(r).ok_or(Refusal::TokenSpendNotProven)?;
            if r.token_spend_entry_sha256.as_deref()!=Some(calculated.as_str()){
                return Err(Refusal::TokenSpendBindingMismatch);
            }
        }
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shape { Absent, Source, Staged }
fn slot_shape(slot:&Slot,r:&TransactionRecord)->Result<Shape,Refusal>{
    match slot {
        Slot::Missing=>Ok(Shape::Absent),
        Slot::Unreadable=>Err(Refusal::UnreadableEntry),
        Slot::Present(w)=>{
            if w.reparse||!w.regular_file||w.hardlink_count!=1 {
                return Err(Refusal::NonRegularReparseOrHardlink);
            }
            if !valid_id(&w.identity)||w.identity.volume!=r.root_identity.volume
                ||!hex_lower(&w.sha256,64) {
                return Err(Refusal::FileIdentityOrHashConflict);
            }
            if w.identity==r.original_identity&&w.sha256==r.source_sha256 {
                Ok(Shape::Source)
            } else if r.staged_identity.as_ref()==Some(&w.identity)
                &&w.sha256==r.destination_sha256 {
                Ok(Shape::Staged)
            } else {
                Err(Refusal::FileIdentityOrHashConflict)
            }
        }
    }
}

/// Total classifier, all paths advisory only. Never issues rollback/apply/delete.
/// Source and destination bytes must be separately verified by a trusted adapter.
/// For unknown/power-loss restart, do not turn a visible disk footprint into
/// a durability claim even if it resembles a committed state.
pub fn classify(r:&TransactionRecord,s:&Scan)->Decision{
    if let Err(e)=check_record(r){return hold(e);}
    let j=&s.journal;
    if !j.checksum_verified||!j.versioned_schema_verified
        ||!j.journal_file_identity_held||!j.journal_flush_confirmed
        ||!j.sequence_monotonic||!j.record_digest_verified {
        return hold(Refusal::MissingOrUntrustedJournal);
    }
    if !hex_lower(&j.journal_sha256,64)||j.journal_sha256!=record_digest(r)
        ||j.transaction_id!=r.transaction_id||j.operation!=r.operation
        ||j.phase!=r.phase||j.monotonic_sequence!=r.monotonic_sequence
        ||j.journal_previous_sha256!=r.journal_previous_sha256 {
        return hold(Refusal::JournalBindingMismatch);
    }
    if !j.owner_identity_verified||j.token_reused_by_other_transaction {
        return hold(Refusal::TokenReplayOrWrongOwner);
    }
    if !j.windows_namespace_aliases_checked {
        return hold(Refusal::UnsafeWindowsNameOrAlias);
    }
    if j.stage_identity_binding_durable!=r.staged_identity.is_some(){
        return hold(Refusal::StageIdentityNotBound);
    }
    if r.phase==JournalPhase::PreviewOnly {
        if j.spent_transaction_id.is_some()||j.spent_operation.is_some()
            ||j.spent_authorization_phase.is_some()||j.spent_sequence.is_some()
            ||j.spent_approval_digest.is_some()||j.spent_entry_sha256.is_some()
            ||j.spent_token_durable||j.spent_token_ledger_verified {
            return hold(Refusal::TokenSpendBindingMismatch);
        }
    }else{
        if !j.spent_token_ledger_verified||!j.spent_token_durable {
            return hold(Refusal::TokenSpendNotProven);
        }
        if j.spent_transaction_id.as_deref()!=Some(r.transaction_id.as_str())
            ||j.spent_operation!=Some(r.operation)
            ||j.spent_authorization_phase!=Some(JournalPhase::ApprovalSpentDurable)
            ||j.spent_sequence!=r.token_spend_sequence
            ||j.spent_approval_digest!=r.owner_approval_digest
            ||j.spent_entry_sha256!=r.token_spend_entry_sha256 {
            return hold(Refusal::TokenSpendBindingMismatch);
        }
    }
    if s.observed_root_identity!=r.root_identity||!s.root_path_scoped {
        return hold(Refusal::RootScopeOrIdentityChanged);
    }
    if !s.ancestry_handle_bound||!s.observed_quiescently {
        return hold(Refusal::PathNotHandleBoundOrRacePossible);
    }
    // Staging may not be observed as a trusted file until a separately
    // durable stage-ID witness has been checkpointed. No guess from path/hash.
    if r.staged_identity.is_none() && !matches!(s.staged,Slot::Missing) {
        return hold(Refusal::StageIdentityNotBound);
    }
    let (current,staged,backup)=match (
        slot_shape(&s.current,r),slot_shape(&s.staged,r),slot_shape(&s.backup,r)
    ){
        (Ok(c),Ok(t),Ok(b))=>(c,t,b),
        (Err(e),_,_)|(_,Err(e),_)|(_,_,Err(e))=>return hold(e)
    };
    let entries=[current,staged,backup];
    let copies_source=entries.iter().filter(|&&x|x==Shape::Source).count();
    let copies_stage=entries.iter().filter(|&&x|x==Shape::Staged).count();
    if copies_source>1||copies_stage>1 {
        return hold(Refusal::InconsistentRenameFootprint);
    }
    if (staged!=Shape::Absent&&staged!=Shape::Staged)
        ||(backup!=Shape::Absent&&backup!=Shape::Source){
        return hold(Refusal::InconsistentRenameFootprint);
    }
    let footprint=(current,staged,backup);
    let result=match r.phase {
        JournalPhase::PreviewOnly => match footprint {
            (Shape::Source,Shape::Absent,Shape::Absent)=>
                observe(Finding::PreviewIntactAwaitOwnerApproval),
            _=>hold(Refusal::JournalAheadOrBehindDisk)
        },
        JournalPhase::ApprovalSpentDurable|JournalPhase::StageCreateIntent =>
            match footprint {
                (Shape::Source,Shape::Absent,Shape::Absent)=>
                    observe(Finding::ApprovalConsumedOriginalIntact),
                _=>hold(Refusal::JournalAheadOrBehindDisk)
            },
        JournalPhase::StageIdentityBound|JournalPhase::StageFlushIntent =>
            match footprint {
                (Shape::Source,Shape::Staged,Shape::Absent)=>
                    observe(Finding::TempExistsFlushUncertain),
                _=>hold(Refusal::JournalAheadOrBehindDisk)
            },
        JournalPhase::TempBytesDurable => match footprint {
            (Shape::Source,Shape::Staged,Shape::Absent)=>
                observe(Finding::TempDurableOriginalIntact),
            _=>hold(Refusal::InterruptedFlushNotProven)
        },
        JournalPhase::BackupRenameIntent => match footprint {
            (Shape::Source,Shape::Staged,Shape::Absent)=>
                observe(Finding::TempDurableOriginalIntact),
            (Shape::Absent,Shape::Staged,Shape::Source)=>
                observe(Finding::BackupHeldMainPathMissing),
            _=>hold(Refusal::JournalAheadOrBehindDisk)
        },
        JournalPhase::BackupMovedObserved => match footprint {
            (Shape::Absent,Shape::Staged,Shape::Source)=>
                observe(Finding::BackupHeldMainPathMissing),
            _=>hold(Refusal::JournalAheadOrBehindDisk)
        },
        JournalPhase::InstallRenameIntent => match footprint {
            (Shape::Absent,Shape::Staged,Shape::Source)=>
                observe(Finding::BackupHeldMainPathMissing),
            (Shape::Staged,Shape::Absent,Shape::Source)=>
                observe(Finding::ReplacementInstalledCommitUncertain),
            _=>hold(Refusal::JournalAheadOrBehindDisk)
        },
        JournalPhase::InstalledObserved => match footprint {
            (Shape::Staged,Shape::Absent,Shape::Source)=>
                observe(Finding::ReplacementInstalledCommitUncertain),
            _=>hold(Refusal::JournalAheadOrBehindDisk)
        },
        JournalPhase::CommitDurable => match footprint {
            (Shape::Staged,Shape::Absent,Shape::Source)=>
                observe(Finding::CommitObservedBackupRetained),
            _=>hold(Refusal::JournalAheadOrBehindDisk)
        }
    };
    if matches!(result.verdict,Verdict::Hold(_)){return result;}
    match s.api_outcome {
        ApiOutcome::FailedUnableToRemoveReplaced1175=>
            return hold(Refusal::ApiUnableToRemoveReplaced1175),
        ApiOutcome::FailedUnableToMoveReplacement1176=>
            return hold(Refusal::ApiUnableToMoveReplacement1176),
        ApiOutcome::FailedUnableToMoveReplacement2_1177=>
            return hold(Refusal::ApiUnableToMoveReplacement2_1177),
        ApiOutcome::FailedOther=>
            return hold(Refusal::ApiOtherFailureRequiresReinspection),
        ApiOutcome::InterruptedOrUnobserved=>
            return hold(Refusal::ApiInterruptedOrUnobserved),
        ApiOutcome::NotAttempted|ApiOutcome::SuccessObserved=>{}
    }
    if s.restart!=RestartCause::ProcessCrash
        ||!s.target_directory_metadata_durability_confirmed {
        return hold(Refusal::PowerLossOrUnknownDurability);
    }
    result
}

pub mod codec;

pub(crate) mod phase;
pub(crate) mod advisory;

pub(crate) mod journal_frame;
pub(crate) mod spend_index;
