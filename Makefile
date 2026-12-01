.PHONY: dev test lint fmt check build release

dev:
	cargo run --locked -- profiles run lounge
test:
	cargo test --locked
lint:
	cargo clippy --locked --all-targets -- -D warnings
fmt:
	cargo fmt
check:
	cargo fmt --check
	cargo clippy --locked --all-targets -- -D warnings
	cargo test --locked
build:
	cargo build --locked --release
release:
	python3 scripts/release.py
