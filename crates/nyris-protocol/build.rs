fn main() {
    println!("cargo:rerun-if-changed=../../proto");
    let fds = protox::compile(
        [
            "nyris/v1/agent.proto",
            "nyris/v1/daemon.proto",
            "nyris/v1/forge.proto",
            "nyris/v1/git.proto",
            "nyris/v1/project.proto",
            "nyris/v1/pty_host.proto",
            "nyris/v1/terminal.proto",
            "nyris/v1/upkeep.proto",
            "nyris/v1/worktree.proto",
        ],
        ["../../proto"],
    )
    .expect("compilation des schémas protobuf");
    prost_build::Config::new()
        // Son URL peut porter un mot de passe : `Debug` écrit à la main (`lib.rs`).
        .skip_debug([".nyris.v1.ProjectClone"])
        // Le plus gros bras de `Request` de loin (24 champs) : en boîte, la requête reste petite.
        .boxed(".nyris.v1.Request.method.agent_hook_event")
        // Page de PR (plus de 400 octets) : en boîte, sinon toute `Response` (et chaque `Envelope`) grossit.
        .boxed(".nyris.v1.Response.result.review")
        .compile_fds(fds)
        .expect("génération du code protobuf");
}
