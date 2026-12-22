fn main() {
    println!("cargo:rerun-if-changed=../../proto");
    let fds = protox::compile(
        [
            "nyris/v1/daemon.proto",
            "nyris/v1/project.proto",
            "nyris/v1/pty_host.proto",
            "nyris/v1/terminal.proto",
            "nyris/v1/worktree.proto",
        ],
        ["../../proto"],
    )
    .expect("compilation des schémas protobuf");
    prost_build::Config::new()
        .compile_fds(fds)
        .expect("génération du code protobuf");
}
