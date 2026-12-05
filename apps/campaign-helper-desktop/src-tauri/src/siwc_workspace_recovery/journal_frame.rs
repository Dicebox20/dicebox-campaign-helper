//! Pure B2-compatible record framing. No paths, I/O, owner attestation,
//! witness persistence, token issuance, or authority to execute.
use super::{codec,TransactionRecord};
use sha2::{Digest,Sha256};

pub(crate) const MAGIC:&[u8;8]=b"DCHB2J01";
pub(crate) const MAX_FRAME_BYTES:usize=8+4+codec::MAX_JSON_BYTES+32;
#[derive(Clone,Debug,PartialEq,Eq)]
pub(crate) struct EncodedFrame{
    pub bytes:Vec<u8>,
    /// SHA-256 of magic, little-endian payload length and canonical JSON.
    /// The same digest is appended as 32 raw bytes, and links the next record.
    pub frame_sha256:String,
}
#[derive(Clone,Debug,PartialEq,Eq)]
pub(crate) struct DecodedFrame{
    pub record:TransactionRecord,
    pub frame_sha256:String,
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) enum FrameError{InvalidRecord,Size,Magic,Digest,Encoding,NonCanonical}
pub(crate) fn encode(record:&TransactionRecord)->Result<EncodedFrame,FrameError>{
    let json=codec::encode_record_only(record).map_err(|_|FrameError::InvalidRecord)?;
    if json.is_empty()||json.len()>codec::MAX_JSON_BYTES{return Err(FrameError::Size);}
    let mut bytes=Vec::with_capacity(json.len()+44);
    bytes.extend_from_slice(MAGIC);
    bytes.extend_from_slice(&(json.len() as u32).to_le_bytes());
    bytes.extend_from_slice(json.as_bytes());
    let digest=Sha256::digest(&bytes);
    let frame_sha256=format!("{digest:x}");
    bytes.extend_from_slice(&digest);
    Ok(EncodedFrame{bytes,frame_sha256})
}
pub(crate) fn decode(bytes:&[u8])->Result<DecodedFrame,FrameError>{
    if bytes.len()<44||bytes.len()>MAX_FRAME_BYTES{return Err(FrameError::Size);}
    if !bytes.starts_with(MAGIC){return Err(FrameError::Magic);}
    let len=u32::from_le_bytes(bytes[8..12].try_into().map_err(|_|FrameError::Size)?) as usize;
    if len==0||len>codec::MAX_JSON_BYTES||len.checked_add(44)!=Some(bytes.len()){
        return Err(FrameError::Size);
    }
    let end=12+len;
    let digest=Sha256::digest(&bytes[..end]);
    if digest.as_slice()!=&bytes[end..]{return Err(FrameError::Digest);}
    let text=std::str::from_utf8(&bytes[12..end]).map_err(|_|FrameError::Encoding)?;
    let record=codec::decode_record_only(text).map_err(|_|FrameError::InvalidRecord)?;
    let canonical=encode(&record)?;
    if canonical.bytes!=bytes{return Err(FrameError::NonCanonical);}
    Ok(DecodedFrame{record,frame_sha256:canonical.frame_sha256})
}

#[cfg(test)]
mod tests{
    use super::*;
    use crate::siwc_workspace_recovery::{phase::{self,NextEntry,PreviewInput},FileIdentity,Operation,record_digest};
    #[test]fn frame_chain_matches_storage_format(){
        let r=phase::preview_candidate(PreviewInput{transaction_id:"a".repeat(32),
            operation:Operation::Apply,root_identity:FileIdentity{volume:1,file_index:1},
            original_identity:FileIdentity{volume:1,file_index:2},source_sha256:"b".repeat(64),
            destination_sha256:"c".repeat(64),relative_path:"apps/campaign-helper-desktop/src/example.ts".into()}).unwrap();
        let f=encode(&r).unwrap();
        assert_eq!(&f.bytes[..8],b"DCHB2J01");
        let payload=codec::encode_record_only(&r).unwrap();
        assert_eq!(&f.bytes[8..12],&(payload.len() as u32).to_le_bytes());
        assert_eq!(&f.bytes[12..12+payload.len()],payload.as_bytes());
        assert_eq!(decode(&f.bytes).unwrap().record,r);
        assert_ne!(f.frame_sha256,record_digest(&r));
        let n=phase::next_candidate(&r,NextEntry::ApprovalSpendCandidate{approval_digest:"d".repeat(64)}).unwrap();
        assert_eq!(n.journal_previous_sha256.as_deref(),Some(f.frame_sha256.as_str()));
        phase::validate_stream(&[r.clone(),n.clone()]).unwrap();
        let mut bad=n;bad.journal_previous_sha256=Some(record_digest(&r));
        assert!(phase::validate_successor(&r,&bad).is_err());
        let mut corrupt=f.bytes.clone();*corrupt.last_mut().unwrap()^=1;
        assert_eq!(decode(&corrupt),Err(FrameError::Digest));
    }
}
