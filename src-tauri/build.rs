fn main() {
    // 把 redapi.exe 内嵌进二进制，做成单文件发行
    // 没有这个文件时生成一个空占位，编译照常过，运行期退回“让用户选 exe”
    let src = std::path::Path::new("binaries/redapi.exe");
    println!("cargo:rerun-if-changed=binaries/redapi.exe");
    let out = std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("redapi_embed.bin");
    match std::fs::read(src) {
        Ok(bytes) => std::fs::write(&out, bytes).unwrap(),
        Err(_) => std::fs::write(&out, b"").unwrap(),
    }
    tauri_build::build()
}
