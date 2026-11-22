// The app ships for Android (`mobile_entry_point` in lib.rs); this entry only lets the crate build on the host.
fn main() {
    hydro_mobile_lib::run()
}
