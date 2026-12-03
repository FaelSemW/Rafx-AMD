fn main() {
    println!("cargo:rustc-link-arg-cdylib=/DELAYLOAD:rafx-probe-delayed.dll");
    println!("cargo:rustc-link-lib=delayimp");
}
