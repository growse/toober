run:
    just fmt
    cargo run

fmt:
    cargo fmt

fix:
    just fmt
    cargo clippy --fix --allow-dirty
