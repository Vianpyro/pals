// migrate!() tracks the migrations it read, not the directory, so a new one needs this rerun
fn main() {
    println!("cargo::rerun-if-changed=../../db/migrations");
}
