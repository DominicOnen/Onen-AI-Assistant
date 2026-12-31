use std::path::PathBuf;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let proto_dir = PathBuf::from("../python-services/proto");
    let proto_file = proto_dir.join("onen.proto");

    println!("cargo:rerun-if-changed={}", proto_file.display());

    let out_dir = PathBuf::from(std::env::var("OUT_DIR")?);
    let include_dir = out_dir.join("proto");
    std::fs::create_dir_all(&include_dir)?;

    // Copy proto file to OUT_DIR for prost-build
    std::fs::copy(&proto_file, include_dir.join("onen.proto"))?;

    prost_build::Config::new()
        .out_dir(&out_dir)
        .extern_path(".onen.Empty", "::prost_types::Empty")
        .compile_protos(&[include_dir.join("onen.proto")], &[include_dir.clone()])?;

    println!("cargo:rustc-env=ONEN_PROTO_DIR={}", out_dir.display());
    Ok(())
}