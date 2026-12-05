/*!
 * A fixed, read-only Chat Continuity Library document.
 * The desktop cannot edit or choose arbitrary file paths through this command.
 * A project continuity synchronization tool updates the same local text
 * after verified per-turn ledger close. Nothing sensitive is stored here.
 */
use std::path::PathBuf;
const MAX_DOCUMENT_BYTES: u64 = 256 * 1024;
fn library_path(root: &std::path::Path) -> PathBuf {
    root.join("DiceBox Campaign Helper")
        .join("library")
        .join("Chat Continuity.md")
}
fn read_document(path: &std::path::Path) -> Result<String, &'static str> {
    let size = std::fs::metadata(path)
        .map_err(|_| "Chat Continuity not yet available")?
        .len();
    if size == 0 || size > MAX_DOCUMENT_BYTES {
        return Err("Chat Continuity document size invalid");
    }
    std::fs::read_to_string(path).map_err(|_| "Chat Continuity document unreadable")
}
#[tauri::command]
pub(crate) fn dch_read_chat_continuity() -> Result<String, &'static str> {
    let local = std::env::var_os("LOCALAPPDATA").ok_or("Windows app data unavailable")?;
    read_document(&library_path(std::path::Path::new(&local)))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fixed_local_library_path_not_caller_controlled() {
        let sample = library_path(std::path::Path::new(r"C:\Synthetic\Local"));
        assert!(sample.ends_with(std::path::Path::new(
            r"DiceBox Campaign Helper\library\Chat Continuity.md"
        )));
    }
    #[test]
    fn oversized_or_absent_document_fails_closed() {
        let missing = std::path::Path::new("not-a-real-dch-chat-continuity-file-v023");
        assert!(read_document(missing).is_err());
        assert_eq!(MAX_DOCUMENT_BYTES, 262144);
    }
}
