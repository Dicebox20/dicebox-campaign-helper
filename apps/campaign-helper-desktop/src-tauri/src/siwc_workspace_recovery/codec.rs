//! DCH T136 strict JSON record/witness codec; pure only.
//! Untrusted JSON witness flags are never independent native evidence.
use super::{check_record,classify,Decision,FileIdentity,JournalPhase,JournalWitness,Operation,Scan,TransactionRecord,JOURNAL_SCHEMA_VERSION};
use serde::{Deserialize,de::{MapAccess,SeqAccess,Visitor,Error as DeError}};
use serde_json::{json,Value,Map};
use std::fmt;
pub const MAX_JSON_BYTES:usize=65_536;
#[derive(Debug,Clone,PartialEq,Eq)]
pub struct CodecError(pub String);
impl fmt::Display for CodecError{
 fn fmt(&self,f:&mut fmt::Formatter<'_>)->fmt::Result{write!(f,"T136 codec: {}",self.0)}
}
impl std::error::Error for CodecError{}
#[derive(Debug,Clone,PartialEq,Eq)]
pub struct ParsedEnvelope{pub record:TransactionRecord,pub witness:JournalWitness}
fn err(x:impl Into<String>)->CodecError{CodecError(x.into())}

// serde_json Value's default deserialize overwrites duplicate keys.
// This recursive visitor rejects duplicate keys at every nesting level.
struct Strict(Value);
struct StrictVisitor;
impl<'de> Deserialize<'de> for Strict{
 fn deserialize<D:serde::Deserializer<'de>>(d:D)->Result<Self,D::Error>{
  d.deserialize_any(StrictVisitor)
 }
}
impl<'de> Visitor<'de> for StrictVisitor{
 type Value=Strict;
 fn expecting(&self,f:&mut fmt::Formatter)->fmt::Result{f.write_str("JSON with unique keys and no floats")}
 fn visit_unit<E:DeError>(self)->Result<Strict,E>{Ok(Strict(Value::Null))}
 fn visit_none<E:DeError>(self)->Result<Strict,E>{Ok(Strict(Value::Null))}
 fn visit_bool<E:DeError>(self,v:bool)->Result<Strict,E>{Ok(Strict(Value::Bool(v)))}
 fn visit_i64<E:DeError>(self,v:i64)->Result<Strict,E>{Ok(Strict(Value::Number(v.into())))}
 fn visit_u64<E:DeError>(self,v:u64)->Result<Strict,E>{Ok(Strict(Value::Number(v.into())))}
 fn visit_f64<E:DeError>(self,_:f64)->Result<Strict,E>{Err(E::custom("float or out-of-range number denied"))}
 fn visit_str<E:DeError>(self,v:&str)->Result<Strict,E>{Ok(Strict(Value::String(v.to_owned())))}
 fn visit_string<E:DeError>(self,v:String)->Result<Strict,E>{Ok(Strict(Value::String(v)))}
 fn visit_seq<A:SeqAccess<'de>>(self,mut a:A)->Result<Strict,A::Error>{
  let mut v=Vec::new();while let Some(x)=a.next_element::<Strict>()?{v.push(x.0);}Ok(Strict(Value::Array(v)))
 }
 fn visit_map<A:MapAccess<'de>>(self,mut a:A)->Result<Strict,A::Error>{
  let mut m=Map::new();
  while let Some((k,v))=a.next_entry::<String,Strict>()?{
   if m.contains_key(&k){return Err(A::Error::custom(format!("duplicate JSON key: {k}")));}
   m.insert(k,v.0);
  }Ok(Strict(Value::Object(m)))
 }
}
fn exact<'a>(v:&'a Value,fields:&[&str],context:&str)->Result<&'a Map<String,Value>,CodecError>{
 let m=v.as_object().ok_or_else(||err(format!("{context}: expected object")))?;
 if m.len()!=fields.len()||m.keys().any(|k|!fields.contains(&k.as_str()))
    ||fields.iter().any(|f|!m.contains_key(*f)){
  return Err(err(format!("{context}: missing or unknown field")));
 }
 Ok(m)
}
fn at<'a>(m:&'a Map<String,Value>,k:&str)->&'a Value{m.get(k).expect("required field verified")}
fn string<'a>(v:&'a Value,k:&str)->Result<&'a str,CodecError>{
 v.as_str().ok_or_else(||err(format!("{k}: expected string")))
}
fn boolean(v:&Value,k:&str)->Result<bool,CodecError>{
 v.as_bool().ok_or_else(||err(format!("{k}: expected boolean")))
}
fn uint(v:&Value,k:&str)->Result<u64,CodecError>{
 let n=v.as_u64().ok_or_else(||err(format!("{k}: expected unsigned JSON integer")))?;
 if n==0{return Err(err(format!("{k}: zero denied")));}
 Ok(n)
}
fn optional<T,F>(v:&Value,f:F)->Result<Option<T>,CodecError>where F:FnOnce(&Value)->Result<T,CodecError>{
 if v.is_null(){Ok(None)}else{f(v).map(Some)}
}
fn hex(v:&Value,n:usize,k:&str)->Result<String,CodecError>{
 let x=string(v,k)?;
 if x.len()!=n||!x.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b)){
  return Err(err(format!("{k}: expected lowercase {n}-hex string")));
 }
 Ok(x.to_owned())
}
fn opt_hex(v:&Value,k:&str)->Result<Option<String>,CodecError>{optional(v,|x|hex(x,64,k))}
fn opt_uint(v:&Value,k:&str)->Result<Option<u64>,CodecError>{optional(v,|x|uint(x,k))}
fn decimal<'a>(v:&'a Value,k:&str)->Result<&'a str,CodecError>{
 let x=string(v,k)?;
 if x.is_empty()||x.starts_with('0')||!x.bytes().all(|b|b.is_ascii_digit()){
  return Err(err(format!("{k}: noncanonical decimal string")));
 }
 Ok(x)
}
fn id(v:&Value,k:&str)->Result<FileIdentity,CodecError>{
 let m=exact(v,&["volume","file_index"],k)?;
 let volume=decimal(at(m,"volume"),"volume")?.parse::<u64>()
  .map_err(|_|err(format!("{k}: volume u64 overflow")))?;
 let file_index=decimal(at(m,"file_index"),"file_index")?.parse::<u128>()
  .map_err(|_|err(format!("{k}: file_index u128 overflow")))?;
 if volume==0||file_index==0{return Err(err(format!("{k}: zero file ID")));}
 Ok(FileIdentity{volume,file_index})
}
fn operation(v:&Value)->Result<Operation,CodecError>{
 match string(v,"operation")?{
  "Apply"=>Ok(Operation::Apply),"OwnerRollback"=>Ok(Operation::OwnerRollback),
  _=>Err(err("unknown operation enum"))
 }
}
fn operation_name(o:Operation)->&'static str{
 match o{Operation::Apply=>"Apply",Operation::OwnerRollback=>"OwnerRollback"}
}
fn phase(v:&Value)->Result<JournalPhase,CodecError>{
 match string(v,"phase")?{
  "PreviewOnly"=>Ok(JournalPhase::PreviewOnly),
  "ApprovalSpentDurable"=>Ok(JournalPhase::ApprovalSpentDurable),
  "StageCreateIntent"=>Ok(JournalPhase::StageCreateIntent),
  "StageIdentityBound"=>Ok(JournalPhase::StageIdentityBound),
  "StageFlushIntent"=>Ok(JournalPhase::StageFlushIntent),
  "TempBytesDurable"=>Ok(JournalPhase::TempBytesDurable),
  "BackupRenameIntent"=>Ok(JournalPhase::BackupRenameIntent),
  "BackupMovedObserved"=>Ok(JournalPhase::BackupMovedObserved),
  "InstallRenameIntent"=>Ok(JournalPhase::InstallRenameIntent),
  "InstalledObserved"=>Ok(JournalPhase::InstalledObserved),
  "CommitDurable"=>Ok(JournalPhase::CommitDurable),
  _=>Err(err("unknown phase enum"))
 }
}
fn phase_name(p:JournalPhase)->&'static str{
 match p{
  JournalPhase::PreviewOnly=>"PreviewOnly",
  JournalPhase::ApprovalSpentDurable=>"ApprovalSpentDurable",
  JournalPhase::StageCreateIntent=>"StageCreateIntent",
  JournalPhase::StageIdentityBound=>"StageIdentityBound",
  JournalPhase::StageFlushIntent=>"StageFlushIntent",
  JournalPhase::TempBytesDurable=>"TempBytesDurable",
  JournalPhase::BackupRenameIntent=>"BackupRenameIntent",
  JournalPhase::BackupMovedObserved=>"BackupMovedObserved",
  JournalPhase::InstallRenameIntent=>"InstallRenameIntent",
  JournalPhase::InstalledObserved=>"InstalledObserved",
  JournalPhase::CommitDurable=>"CommitDurable",
 }
}
const RF:&[&str]=&["version","transaction_id","monotonic_sequence","operation","phase",
 "root_identity","original_identity","staged_identity","source_sha256","destination_sha256",
 "owner_approval_digest","token_spend_sequence","token_spend_entry_sha256","relative_path",
 "main_basename","staged_basename","backup_basename","journal_previous_sha256"];
const WF:&[&str]=&["checksum_verified","versioned_schema_verified","journal_file_identity_held",
 "journal_flush_confirmed","sequence_monotonic","spent_token_ledger_verified",
 "spent_token_durable","token_reused_by_other_transaction","owner_identity_verified",
 "record_digest_verified","journal_sha256","transaction_id","operation","phase",
 "monotonic_sequence","journal_previous_sha256","stage_identity_binding_durable",
 "windows_namespace_aliases_checked","spent_transaction_id","spent_operation",
 "spent_authorization_phase","spent_sequence","spent_approval_digest","spent_entry_sha256"];
fn parse_record(v:&Value)->Result<TransactionRecord,CodecError>{
 let m=exact(v,RF,"record")?;
 let version=uint(at(m,"version"),"version")?;
 if version!=u64::from(JOURNAL_SCHEMA_VERSION){return Err(err("unsupported version"));}
 let r=TransactionRecord{
  version:version as u32,
  transaction_id:hex(at(m,"transaction_id"),32,"transaction_id")?,
  monotonic_sequence:uint(at(m,"monotonic_sequence"),"monotonic_sequence")?,
  operation:operation(at(m,"operation"))?,phase:phase(at(m,"phase"))?,
  root_identity:id(at(m,"root_identity"),"root_identity")?,
  original_identity:id(at(m,"original_identity"),"original_identity")?,
  staged_identity:optional(at(m,"staged_identity"),|x|id(x,"staged_identity"))?,
  source_sha256:hex(at(m,"source_sha256"),64,"source_sha256")?,
  destination_sha256:hex(at(m,"destination_sha256"),64,"destination_sha256")?,
  owner_approval_digest:opt_hex(at(m,"owner_approval_digest"),"owner_approval_digest")?,
  token_spend_sequence:opt_uint(at(m,"token_spend_sequence"),"token_spend_sequence")?,
  token_spend_entry_sha256:opt_hex(at(m,"token_spend_entry_sha256"),"token_spend_entry_sha256")?,
  relative_path:string(at(m,"relative_path"),"relative_path")?.to_owned(),
  main_basename:string(at(m,"main_basename"),"main_basename")?.to_owned(),
  staged_basename:string(at(m,"staged_basename"),"staged_basename")?.to_owned(),
  backup_basename:string(at(m,"backup_basename"),"backup_basename")?.to_owned(),
  journal_previous_sha256:opt_hex(at(m,"journal_previous_sha256"),"journal_previous_sha256")?,
 };
 check_record(&r).map_err(|x|err(format!("typed T135 record refused: {x:?}")))?;
 Ok(r)
}
fn parse_witness(v:&Value)->Result<JournalWitness,CodecError>{
 let m=exact(v,WF,"witness")?;
 Ok(JournalWitness{
  checksum_verified:boolean(at(m,"checksum_verified"),"checksum_verified")?,
  versioned_schema_verified:boolean(at(m,"versioned_schema_verified"),"versioned_schema_verified")?,
  journal_file_identity_held:boolean(at(m,"journal_file_identity_held"),"journal_file_identity_held")?,
  journal_flush_confirmed:boolean(at(m,"journal_flush_confirmed"),"journal_flush_confirmed")?,
  sequence_monotonic:boolean(at(m,"sequence_monotonic"),"sequence_monotonic")?,
  spent_token_ledger_verified:boolean(at(m,"spent_token_ledger_verified"),"spent_token_ledger_verified")?,
  spent_token_durable:boolean(at(m,"spent_token_durable"),"spent_token_durable")?,
  token_reused_by_other_transaction:boolean(at(m,"token_reused_by_other_transaction"),"token_reused_by_other_transaction")?,
  owner_identity_verified:boolean(at(m,"owner_identity_verified"),"owner_identity_verified")?,
  record_digest_verified:boolean(at(m,"record_digest_verified"),"record_digest_verified")?,
  journal_sha256:hex(at(m,"journal_sha256"),64,"journal_sha256")?,
  transaction_id:hex(at(m,"transaction_id"),32,"transaction_id")?,
  operation:operation(at(m,"operation"))?,phase:phase(at(m,"phase"))?,
  monotonic_sequence:uint(at(m,"monotonic_sequence"),"monotonic_sequence")?,
  journal_previous_sha256:opt_hex(at(m,"journal_previous_sha256"),"journal_previous_sha256")?,
  stage_identity_binding_durable:boolean(at(m,"stage_identity_binding_durable"),"stage_identity_binding_durable")?,
  windows_namespace_aliases_checked:boolean(at(m,"windows_namespace_aliases_checked"),"windows_namespace_aliases_checked")?,
  spent_transaction_id:optional(at(m,"spent_transaction_id"),|x|hex(x,32,"spent_transaction_id"))?,
  spent_operation:optional(at(m,"spent_operation"),operation)?,
  spent_authorization_phase:optional(at(m,"spent_authorization_phase"),|x|{
   let value=phase(x)?;
   if value!=JournalPhase::ApprovalSpentDurable{return Err(err("spent authorization phase must be ApprovalSpentDurable"));}
   Ok(value)
  })?,
  spent_sequence:opt_uint(at(m,"spent_sequence"),"spent_sequence")?,
  spent_approval_digest:opt_hex(at(m,"spent_approval_digest"),"spent_approval_digest")?,
  spent_entry_sha256:opt_hex(at(m,"spent_entry_sha256"),"spent_entry_sha256")?,
 })
}
pub fn decode_strict(input:&str)->Result<ParsedEnvelope,CodecError>{
 if input.len()>MAX_JSON_BYTES{return Err(err("JSON envelope exceeds 65536 bytes"));}
 let value:Strict=serde_json::from_str(input).map_err(|x|err(x.to_string()))?;
 let obj=exact(&value.0,&["record","witness"],"envelope")?;
 Ok(ParsedEnvelope{
  record:parse_record(at(obj,"record"))?,
  witness:parse_witness(at(obj,"witness"))?,
 })
}
fn id_json(i:&FileIdentity)->Value{
 json!({"volume":i.volume.to_string(),"file_index":i.file_index.to_string()})
}
fn record_json(r:&TransactionRecord)->Value{
 json!({
  "version":r.version,"transaction_id":r.transaction_id,
  "monotonic_sequence":r.monotonic_sequence,
  "operation":operation_name(r.operation),"phase":phase_name(r.phase),
  "root_identity":id_json(&r.root_identity),"original_identity":id_json(&r.original_identity),
  "staged_identity":r.staged_identity.as_ref().map(id_json),
  "source_sha256":r.source_sha256,"destination_sha256":r.destination_sha256,
  "owner_approval_digest":r.owner_approval_digest,
  "token_spend_sequence":r.token_spend_sequence,
  "token_spend_entry_sha256":r.token_spend_entry_sha256,
  "relative_path":r.relative_path,"main_basename":r.main_basename,
  "staged_basename":r.staged_basename,"backup_basename":r.backup_basename,
  "journal_previous_sha256":r.journal_previous_sha256
 })
}
fn witness_json(w:&JournalWitness)->Value{
 json!({
  "checksum_verified":w.checksum_verified,
  "versioned_schema_verified":w.versioned_schema_verified,
  "journal_file_identity_held":w.journal_file_identity_held,
  "journal_flush_confirmed":w.journal_flush_confirmed,
  "sequence_monotonic":w.sequence_monotonic,
  "spent_token_ledger_verified":w.spent_token_ledger_verified,
  "spent_token_durable":w.spent_token_durable,
  "token_reused_by_other_transaction":w.token_reused_by_other_transaction,
  "owner_identity_verified":w.owner_identity_verified,
  "record_digest_verified":w.record_digest_verified,
  "journal_sha256":w.journal_sha256,
  "transaction_id":w.transaction_id,
  "operation":operation_name(w.operation),"phase":phase_name(w.phase),
  "monotonic_sequence":w.monotonic_sequence,
  "journal_previous_sha256":w.journal_previous_sha256,
  "stage_identity_binding_durable":w.stage_identity_binding_durable,
  "windows_namespace_aliases_checked":w.windows_namespace_aliases_checked,
  "spent_transaction_id":w.spent_transaction_id,
  "spent_operation":w.spent_operation.map(operation_name),
  "spent_authorization_phase":w.spent_authorization_phase.map(phase_name),
  "spent_sequence":w.spent_sequence,
  "spent_approval_digest":w.spent_approval_digest,
  "spent_entry_sha256":w.spent_entry_sha256
 })
}
// Canonical object order is explicit, independent of transitive serde_json features.
fn canonical_value(v:Value)->Value{
 match v{
  Value::Object(m)=>{
   let mut entries:Vec<_>=m.into_iter().collect();
   entries.sort_by(|a,b|a.0.cmp(&b.0));
   Value::Object(entries.into_iter().map(|(k,v)|(k,canonical_value(v))).collect())
  },
  Value::Array(a)=>Value::Array(a.into_iter().map(canonical_value).collect()),
  scalar=>scalar,
 }
}
pub fn encode_canonical(e:&ParsedEnvelope)->Result<String,CodecError>{
 let v=canonical_value(json!({"record":record_json(&e.record),"witness":witness_json(&e.witness)}));
 let wire=serde_json::to_string(&v).map_err(|x|err(x.to_string()))?;
 if decode_strict(&wire)?!=*e{return Err(err("typed canonical roundtrip mismatch"));}
 Ok(wire)
}
/// The supplied scan must originate from independent trusted native evidence.
/// Persisted witness claims must never replace the supplied machine observations.
/// This function remains purely advisory and is not an authorization boundary.
pub fn decode_and_classify(input:&str,scan:&Scan)->Result<Decision,CodecError>{
 let parsed=decode_strict(input)?;
 if parsed.witness!=scan.journal{
  return Err(err("decoded witness disagrees with independently supplied scan"));
 }
 Ok(classify(&parsed.record,scan))
}


// T136-B2 extension: strict record-only codec (no witness persisted).
// Reuses the T136 recursive duplicate-key rejection and T135 typed validator.
pub fn decode_record_only(input: &str) -> Result<TransactionRecord, CodecError> {
    if input.len() > MAX_JSON_BYTES {
        return Err(err("record JSON exceeds 65536-byte bound"));
    }
    let strict: Strict=serde_json::from_str(input).map_err(|e| err(e.to_string()))?;
    parse_record(&strict.0)
}
pub fn encode_record_only(record: &TransactionRecord) -> Result<String, CodecError> {
    check_record(record).map_err(|e|err(format!("invalid T135 record: {e:?}")))?;
    let wire=serde_json::to_string(&canonical_value(record_json(record)))
        .map_err(|e|err(e.to_string()))?;
    let decoded=decode_record_only(&wire)?;
    if decoded != *record {return Err(err("record-only canonical roundtrip mismatch"));}
    Ok(wire)
}
