//! Exact pending-test proposal consumption shared by approval and cancellation.
use std::sync::Mutex;

pub(crate) fn take_matching<T,F>(slot:&Mutex<Option<T>>,proposal_id:&str,id:F)->Result<T,&'static str>
where F:Fn(&T)->&str {
    if proposal_id.len()!=32 || !proposal_id.bytes().all(|b|b.is_ascii_hexdigit()){
        return Err("DCH_TEST_APPROVAL_INVALID");
    }
    let mut lock=slot.lock().map_err(|_|"DCH_TEST_RUNNER_NOT_AVAILABLE")?;
    let pending=lock.as_ref().ok_or("DCH_TEST_NO_PENDING_APPROVAL")?;
    if id(pending)!=proposal_id{return Err("DCH_TEST_APPROVAL_INVALID");}
    lock.take().ok_or("DCH_TEST_RUNNER_NOT_AVAILABLE")
}

#[cfg(test)]
mod tests{
    use super::*;
    use std::sync::{Arc,Barrier};
    use std::thread;
    const A:&str="aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const B:&str="bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    fn take(s:&Mutex<Option<String>>,id:&str)->Result<String,&'static str>{take_matching(s,id,String::as_str)}
    #[test] fn exact_dismiss_consumes(){let s=Mutex::new(Some(A.to_owned()));assert_eq!(take(&s,A),Ok(A.to_owned()));assert_eq!(take(&s,A),Err("DCH_TEST_NO_PENDING_APPROVAL"));}
    #[test] fn wrong_token_preserves(){let s=Mutex::new(Some(A.to_owned()));assert_eq!(take(&s,B),Err("DCH_TEST_APPROVAL_INVALID"));assert_eq!(take(&s,A),Ok(A.to_owned()));}
    #[test] fn malformed_preserves(){let s=Mutex::new(Some(A.to_owned()));assert!(take(&s,"bad").is_err());assert_eq!(take(&s,A),Ok(A.to_owned()));}
    #[test] fn stale_token_cannot_cancel_replacement(){let s=Mutex::new(Some(B.to_owned()));assert!(take(&s,A).is_err());assert_eq!(take(&s,B),Ok(B.to_owned()));}
    #[test] fn no_pending_denied(){let s=Mutex::new(None);assert_eq!(take(&s,A),Err("DCH_TEST_NO_PENDING_APPROVAL"));}
    #[test] fn approve_cancel_race_only_one_consumes(){
        for _ in 0..100{
            let s=Arc::new(Mutex::new(Some(A.to_owned())));
            let b=Arc::new(Barrier::new(3));
            let handles:Vec<_>=(0..2).map(|_|{
                let s=s.clone();let b=b.clone();
                thread::spawn(move||{b.wait();take(&s,A)})
            }).collect();
            b.wait();
            let out:Vec<_>=handles.into_iter().map(|h|h.join().unwrap()).collect();
            assert_eq!(out.iter().filter(|x|x.is_ok()).count(),1);
            assert_eq!(out.iter().filter(|x|**x==Err("DCH_TEST_NO_PENDING_APPROVAL")).count(),1);
        }
    }
    #[test] fn poisoned_lock_fails_closed(){
        let s=Arc::new(Mutex::new(Some(A.to_owned())));
        let p=s.clone();
        assert!(thread::spawn(move||{let _g=p.lock().unwrap();panic!("synthetic poison");}).join().is_err());
        assert_eq!(take(&s,A),Err("DCH_TEST_RUNNER_NOT_AVAILABLE"));
    }
}