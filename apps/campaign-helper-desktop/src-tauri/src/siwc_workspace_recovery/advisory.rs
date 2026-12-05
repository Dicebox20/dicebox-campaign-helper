//! UI-only recovery advisory. No filesystem side effects or recovery authority.
//! A process-local observation never certifies journal durability or clearance.
use serde_json::{json,Value};
use std::sync::atomic::{AtomicU8,Ordering};

const UNCONFIGURED:u8=0;
const IN_FLIGHT:u8=1;
const UNCERTAIN:u8=2;
static WRITE_STATE:AtomicU8=AtomicU8::new(UNCONFIGURED);

/// Tracks the existing native write attempt, not owner approval or a journal.
/// An unresolved result is sticky within this process; later success cannot
/// erase it. Restart loses this observation, and returns UNAVAILABLE, not CLEAR.
pub(crate) struct WriteObservation<'a>{
    state:&'a AtomicU8,
    owns_in_flight:bool,
}
impl WriteObservation<'static>{
    pub(crate) fn begin()->Result<Self,&'static str>{Self::begin_in(&WRITE_STATE)}
}
impl<'a> WriteObservation<'a>{
    fn begin_in(state:&'a AtomicU8)->Result<Self,&'static str>{
        // Called under the native mutation mutex. Never allow a subsequent
        // owner-approved write to bypass an unresolved process-local hold.
        state.compare_exchange(UNCONFIGURED,IN_FLIGHT,Ordering::SeqCst,Ordering::SeqCst)
            .map_err(|_|"DCH_SELFDEV_RECOVERY_HOLD")?;
        Ok(Self{state,owns_in_flight:true})
    }
    /// Only observed matching bytes AND successful backup cleanup may clear
    /// this specific in-flight observation. It cannot clear an earlier HOLD.
    pub(crate) fn verified(mut self,backup_removed:bool){
        if self.owns_in_flight&&backup_removed{
            let _=self.state.compare_exchange(IN_FLIGHT,UNCONFIGURED,Ordering::SeqCst,Ordering::SeqCst);
            self.owns_in_flight=false;
        }
        // Drop marks the observation uncertain when verification/cleanup failed.
    }
}
impl Drop for WriteObservation<'_>{
    fn drop(&mut self){
        if self.owns_in_flight{self.state.store(UNCERTAIN,Ordering::SeqCst);}
    }
}
fn describe(state:u8)->Value{
    let (status,reason)=match state{
        UNCONFIGURED=>("UNAVAILABLE","JOURNAL_NOT_CONFIGURED"),
        IN_FLIGHT=>("HOLD","JOURNAL_UNVERIFIED"),
        _=>("HOLD","RECOVERY_REQUIRED"),
    };
    json!({"operation":"dicebox.development.workspace-recovery-status",
        "status":status,"reasonCode":reason,
        "noWrite":true,"automaticRecoveryAuthorized":false,"ownerApprovalRequired":true})
}
/// Read-only status for the process-local write HOLD; no journal enrollment or recovery authority.
pub(crate) fn inspect()->Value{describe(WRITE_STATE.load(Ordering::SeqCst))}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn unavailable_is_not_clear_or_authority(){
        let v=describe(UNCONFIGURED);
        assert_eq!(v.as_object().unwrap().len(),6);
        assert_eq!(v["status"],"UNAVAILABLE");
        assert_eq!(v["reasonCode"],"JOURNAL_NOT_CONFIGURED");
        assert_eq!(v["noWrite"],true);
        assert_eq!(v["automaticRecoveryAuthorized"],false);
        assert_eq!(v["ownerApprovalRequired"],true);
    }
    #[test]fn verified_attempt_cannot_erase_prior_uncertainty(){
        let state=AtomicU8::new(UNCONFIGURED);
        let attempt=WriteObservation::begin_in(&state).unwrap();
        assert_eq!(describe(state.load(Ordering::SeqCst))["reasonCode"],"JOURNAL_UNVERIFIED");
        assert!(matches!(WriteObservation::begin_in(&state),Err("DCH_SELFDEV_RECOVERY_HOLD")));
        attempt.verified(true);
        assert_eq!(state.load(Ordering::SeqCst),UNCONFIGURED);
        drop(WriteObservation::begin_in(&state).unwrap());
        assert_eq!(describe(state.load(Ordering::SeqCst))["reasonCode"],"RECOVERY_REQUIRED");
        assert!(matches!(WriteObservation::begin_in(&state),Err("DCH_SELFDEV_RECOVERY_HOLD")));
        assert_eq!(state.load(Ordering::SeqCst),UNCERTAIN);
    }
    #[test]fn retained_backup_remains_advisory_hold(){
        let state=AtomicU8::new(UNCONFIGURED);
        WriteObservation::begin_in(&state).unwrap().verified(false);
        assert!(matches!(WriteObservation::begin_in(&state),Err("DCH_SELFDEV_RECOVERY_HOLD")));
        assert_eq!(describe(state.load(Ordering::SeqCst))["status"],"HOLD");
        assert_eq!(describe(state.load(Ordering::SeqCst))["automaticRecoveryAuthorized"],false);
    }
}
