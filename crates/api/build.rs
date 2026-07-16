//! Build script для генерации gRPC кода из proto файлов

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Генерируем код из proto файлов только если они существуют
    let manifest_dir = std::env::var("CARGO_MANIFEST_DIR")?;
    let proto_file = std::path::Path::new(&manifest_dir).join("proto").join("stalkdb.proto");
    
    if proto_file.exists() {
        let proto_dir = std::path::Path::new(&manifest_dir).join("proto");
        let out_dir = std::path::Path::new(&manifest_dir).join("src").join("generated");
        
        // Создаём директорию для сгенерированных файлов если её нет
        if let Some(parent) = out_dir.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::create_dir_all(&out_dir)?;
        
        tonic_build::configure()
            .build_server(true)
            .build_client(true)
            .out_dir(&out_dir)
            .compile(
                &[proto_file.to_str().ok_or("Invalid proto file path")?],
                &[proto_dir.to_str().ok_or("Invalid proto dir path")?],
            )?;
    }
    Ok(())
}

