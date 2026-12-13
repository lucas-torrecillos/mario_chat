fn main() -> Result<(), Box<dyn std::error::Error>> {
    #[cfg(feature = "grpc")]
    {
        println!("cargo:rerun-if-changed=../../proto/realtime.proto");
        tonic_build::configure()
            .build_server(true)
            .build_client(true)
            .compile_protos(&["../../proto/realtime.proto"], &["../../proto"])?;
    }

    Ok(())
}