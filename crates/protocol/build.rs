fn main() -> std::io::Result<()> {
    let schema = "../../proto/mseek/protocol/control.proto";
    println!("cargo:rerun-if-changed={schema}");
    prost_build::Config::new()
        .extern_path(
            ".mseek.control.v1.ValidateRequest",
            "crate::pb::ValidateRequest",
        )
        .compile_protos(&[schema], &["../../proto"])
}
