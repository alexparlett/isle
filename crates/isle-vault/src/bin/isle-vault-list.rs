//! Lists Proton Pass's logins for Isle without their secrets (B213): `isle-vault-list <pass-cli>`.

fn main() {
    let program = std::env::args_os().nth(1).map(std::path::PathBuf::from);
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("a runtime");
    println!(
        "{}",
        runtime.block_on(isle_vault::proton::lister_answer(program))
    );
}
