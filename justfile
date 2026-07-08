run:
    just fmt
    cargo run

fmt:
    cargo fmt

fix:
    cargo clippy --fix --allow-dirty
