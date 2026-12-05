#[cfg(all(feature = "relay-debug-candidate", not(debug_assertions)))]
compile_error!("The relay candidate is for isolated debug builds only, never release builds.");
fn main() {
    dicebox_campaign_helper_desktop_lib::run();
}
